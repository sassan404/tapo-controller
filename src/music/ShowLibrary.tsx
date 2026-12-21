import { useEffect, useState } from 'react';
import { invoke } from '../invoke';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { clock } from './showTypes';

export interface ShowSummary {
  title: string;
  file_name: string;
  /** Where the lights come from, such as a map's difficulty. */
  origin: string;
  length_seconds: number;
  moment_count: number;
  colors: { hue: number; saturation: number; brightness: number }[];
  /** Set for an automatic show. */
  variation: number | null;
}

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

const smallButton = 'px-2.5 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50';

/** Saves the open show under a name, and lists, opens, renames and deletes saved ones. */
export function ShowLibrary({ openShow, onOpened }: {
  /** The show that is open, which can be saved. */
  openShow: ShowSummary | null;
  onOpened: (summary: ShowSummary) => void;
}) {
  const [shows, setShows] = useState<SavedShow[]>([]);
  const [name, setName] = useState('');
  const [renaming, setRenaming] = useState<{ id: string; name: string } | null>(null);
  const [deleting, setDeleting] = useState('');
  const [missingSong, setMissingSong] = useState<{ id: string; songName: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [saved, setSaved] = useState('');

  const load = () => invoke<SavedShow[]>('list_saved_shows').then(setShows).catch(listError => setError(String(listError)));

  useEffect(() => { load(); }, []);
  useEffect(() => setName(openShow?.title ?? ''), [openShow?.title]);

  const run = async (action: () => Promise<void>) => {
    setError('');
    setSaved('');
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

  const save = () => run(async () => {
    await invoke('save_show', { name });
    setSaved(`Saved as "${name.trim()}".`);
  });

  const handleOpened = (opened: OpenedSavedShow | null, id: string) => {
    if (!opened) return;
    if (opened.kind === 'song_missing') {
      setMissingSong({ id, songName: opened.song_name });
    } else {
      setMissingSong(null);
      onOpened(opened.summary);
    }
  };

  const open = (id: string) => run(async () => handleOpened(await invoke<OpenedSavedShow>('open_saved_show', { id }), id));
  const findSong = (id: string) => run(async () => handleOpened(await invoke<OpenedSavedShow | null>('find_saved_song', { id }), id));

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
      {openShow && (
        <form onSubmit={event => { event.preventDefault(); save(); }} className="flex flex-wrap gap-2">
          <label className="flex-1 min-w-[160px]">
            <span className="sr-only">Name of the show</span>
            <input value={name} onChange={event => setName(event.target.value)} maxLength={100} placeholder="Name of the show"
              className="w-full px-2 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200 focus:outline-none focus:border-violet-500" />
          </label>
          <button type="submit" disabled={busy || !name.trim()} className={smallButton}>Save as a new show</button>
        </form>
      )}
      {saved && <p role="status" className="text-xs text-emerald-400">{saved}</p>}

      {shows.length === 0 && <p className="text-xs text-zinc-500">No saved shows yet.</p>}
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
              <button type="button" disabled={busy} onClick={() => open(show.id)} className={smallButton}>Open</button>
              <button type="button" disabled={busy} onClick={() => setRenaming({ id: show.id, name: show.name })} className={smallButton}>Rename</button>
              <button type="button" disabled={busy} onClick={() => remove(show.id)} onBlur={() => setDeleting('')}
                className={`${smallButton} ${deleting === show.id ? '!bg-red-600 !text-white' : ''}`}>
                {deleting === show.id ? 'Really delete?' : 'Delete'}
              </button>
            </div>
            {missingSong?.id === show.id && (
              <div role="alert" className="text-xs text-amber-400 space-y-1">
                <p>{missingSong.songName} is no longer where it was saved. Show the app where it is now.</p>
                <button type="button" disabled={busy} onClick={() => findSong(show.id)} className={smallButton}>Find the song</button>
              </div>
            )}
          </li>
        ))}
      </ul>
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
    </section>
  );
}
