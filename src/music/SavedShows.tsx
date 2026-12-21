import { useEffect, useRef, useState } from 'react';
import { invoke } from '../invoke';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { clock, ShowSummary } from './showTypes';
import { useOverwriteQuestion } from './OverwriteQuestion';
import { rememberedVolume, sendVolume } from './showVolume';

interface SavedShow {
  id: string;
  name: string;
  saved_at: string;
  song_name: string;
  length_seconds: number;
  moment_count: number;
  song_found: boolean;
}

type OpenedSavedShow = { kind: 'show'; summary: ShowSummary } | { kind: 'song_missing'; song_name: string };

type NextStep = 'play' | 'edit';

const smallButton = 'px-2.5 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50';

/** Lists the saved shows, and plays, edits, renames and deletes them. */
export function SavedShows({ ip, onEdit }: {
  ip: string;
  /** Called once the chosen show is open. */
  onEdit: () => void;
}) {
  const [shows, setShows] = useState<SavedShow[]>([]);
  const [renaming, setRenaming] = useState<{ id: string; name: string } | null>(null);
  const [deleting, setDeleting] = useState('');
  const [missingSong, setMissingSong] = useState<{ id: string; songName: string; next: NextStep } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');

  const load = () => invoke<SavedShow[]>('list_saved_shows').then(setShows).catch(listError => setError(String(listError)));

  const { askFirst, question } = useOverwriteQuestion();
  const isShown = useRef(false);
  useEffect(() => {
    isShown.current = true;
    load();
    return () => { isShown.current = false; };
  }, []);

  const run = async (action: () => Promise<void>) => {
    setError('');
    setBusy(true);
    try {
      await action();
    } catch (actionError) {
      setError(String(actionError));
    } finally {
      setBusy(false);
      load();
    }
  };

  /** Opens a copy of the show, then plays it or lets the Studio edit it. */
  const open = (id: string, next: NextStep, opening: () => Promise<OpenedSavedShow | null>) => run(async () => {
    const opened = await opening();
    if (!opened) return;
    if (opened.kind === 'song_missing') {
      setMissingSong({ id, songName: opened.song_name, next });
      return;
    }
    setMissingSong(null);
    if (next === 'edit') {
      // Reading a song takes a moment, and another page may be open by now
      if (isShown.current) onEdit();
    } else {
      // The player in the Studio sets it only once it has been shown
      await sendVolume(rememberedVolume());
      await invoke('play_show', { req: { ip } });
    }
  });
  const openSaved = (id: string, next: NextStep) =>
    askFirst(() => open(id, next, () => invoke<OpenedSavedShow>('open_saved_show', { id })));

  const rename = () => run(async () => {
    if (!renaming) return;
    await invoke('rename_saved_show', { id: renaming.id, name: renaming.name });
    setRenaming(null);
  });

  const remove = (id: string) => {
    if (deleting !== id) {
      setDeleting(id);
      return;
    }
    setDeleting('');
    run(() => invoke('delete_saved_show', { id }));
  };

  return (
    <section aria-label="Saved shows" className="bg-zinc-900/50 rounded-xl p-4 space-y-3">
      <h2 className="text-sm text-zinc-400">Saved shows</h2>
      {question}
      {shows.length === 0 && <p className="text-xs text-zinc-500">No saved shows yet. Make one under Show in the Studio.</p>}
      <ul className="space-y-2">
        {shows.map(show => (
          <li key={show.id} className="p-2 rounded-lg bg-zinc-900 space-y-1">
            {renaming?.id === show.id ? (
              <form onSubmit={event => { event.preventDefault(); rename(); }} className="flex flex-wrap gap-2">
                <label className="flex-1 min-w-[140px]">
                  <span className="sr-only">New name</span>
                  <input autoFocus value={renaming.name} maxLength={100} onChange={event => setRenaming({ id: show.id, name: event.target.value })}
                    onKeyDown={event => { if (event.key === 'Escape') setRenaming(null); }}
                    className="w-full px-2 py-1 bg-zinc-950 border border-zinc-800 rounded-lg text-sm text-zinc-200" />
                </label>
                <button type="submit" disabled={busy || !renaming.name.trim()} className={smallButton}>Rename</button>
                <button type="button" onClick={() => setRenaming(null)} className={smallButton}>Cancel</button>
              </form>
            ) : (
              <p className="text-sm font-medium break-words">{show.name}</p>
            )}
            <p className="text-xs text-zinc-500 break-words">
              {show.song_name} · {clock(show.length_seconds)} · {show.moment_count} moments
              {!show.song_found && <span className="text-amber-400"> · the song has moved</span>}
            </p>
            <div className="flex flex-wrap gap-1">
              <button type="button" disabled={busy} aria-label={`Play ${show.name}`} onClick={() => openSaved(show.id, 'play')} className={smallButton}>Play</button>
              <button type="button" disabled={busy} aria-label={`Edit ${show.name}`} onClick={() => openSaved(show.id, 'edit')} className={smallButton}>Edit</button>
              <button type="button" disabled={busy} onClick={() => setRenaming({ id: show.id, name: show.name })} className={smallButton}>Rename</button>
              <button type="button" disabled={busy} onClick={() => remove(show.id)} onBlur={() => setDeleting('')}
                className={`${smallButton} ${deleting === show.id ? '!bg-red-600 !text-white' : ''}`}>
                {deleting === show.id ? 'Really delete?' : 'Delete'}
              </button>
            </div>
            {missingSong?.id === show.id && (
              <div role="alert" className="text-xs text-amber-400 space-y-1">
                <p>{missingSong.songName} is no longer where it was saved. Show the app where it is now.</p>
                <button type="button" disabled={busy} className={smallButton}
                  onClick={() => askFirst(() => open(show.id, missingSong.next, () => invoke<OpenedSavedShow | null>('find_saved_song', { id: show.id })))}>Find the song</button>
              </div>
            )}
          </li>
        ))}
      </ul>
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
    </section>
  );
}
