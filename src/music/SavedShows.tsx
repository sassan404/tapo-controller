import { useEffect, useRef, useState } from 'react';
import { invoke } from '../invoke';
import { SavedCard } from '../components/LookCard';
import { plainButtonClassName } from '../components/NameForm';
import { clock, ShowSummary } from './showTypes';
import { useOverwriteQuestion } from './OverwriteQuestion';
import { rememberedVolume, sendVolume } from './showVolume';

export interface SavedShow {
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

/** The saved shows, and what plays, edits, renames and deletes them. `onEdit` is called once the chosen show is open. */
export function useSavedShows(ip: string, onEdit: () => void) {
  const [shows, setShows] = useState<SavedShow[]>([]);
  const [missingSong, setMissingSong] = useState<{ id: string; songName: string; next: NextStep } | null>(null);
  const [busy, setBusy] = useState(false);
  const [loadError, setLoadError] = useState('');
  const [error, setError] = useState('');

  const load = () => invoke<SavedShow[]>('list_saved_shows')
    .then(saved => { setShows(saved); setLoadError(''); })
    .catch(listError => setLoadError(String(listError)));

  const { askFirst, question } = useOverwriteQuestion();
  const isShown = useRef(false);
  useEffect(() => {
    isShown.current = true;
    load();
    return () => { isShown.current = false; };
  }, []);

  /** Tells whether it worked. */
  const run = async (action: () => Promise<unknown>) => {
    setError('');
    setBusy(true);
    try {
      await action();
      return true;
    } catch (actionError) {
      setError(String(actionError));
      return false;
    } finally {
      await load();
      setBusy(false);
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

  return {
    shows,
    missingSong,
    busy,
    error: error || loadError,
    /** Asks before a show with unsaved changes is replaced, or null. */
    question,
    open: (id: string, next: NextStep) => askFirst(() => open(id, next, () => invoke<OpenedSavedShow>('open_saved_show', { id }))),
    findSong: (id: string, next: NextStep) => askFirst(() => open(id, next, () => invoke<OpenedSavedShow | null>('find_saved_song', { id }))),
    rename: (id: string, name: string) => run(() => invoke('rename_saved_show', { id, name })),
    remove: (id: string) => run(() => invoke('delete_saved_show', { id })),
  };
}

export function SavedShowCard({ show, savedShows }: { show: SavedShow; savedShows: ReturnType<typeof useSavedShows> }) {
  const { busy, missingSong, open, findSong, rename, remove } = savedShows;
  return (
    <div className="space-y-2">
      {/* Shows can share a name */}
      <SavedCard kind="show" id={show.id} name={show.name} savedItems={[]} busy={busy}
        actions={[{ label: 'Edit', onSelect: () => open(show.id, 'edit'), disabled: busy }]}
        deletingNote="The song stays where it is."
        onRename={name => rename(show.id, name)} onDelete={() => remove(show.id)}>
        <button type="button" disabled={busy} aria-label={`Play ${show.name}`} onClick={() => open(show.id, 'play')}
          className="w-full p-3 space-y-1 text-left text-sm rounded-lg bg-zinc-900/50 text-zinc-300 transition-colors break-words enabled:hover:bg-zinc-800 disabled:opacity-50">
          <span className="block pr-7">{show.name}</span>
          <span className="block text-xs text-zinc-500">
            Show · {show.song_name} · {clock(show.length_seconds)} · {show.moment_count} moments
            {!show.song_found && <span className="text-amber-400"> · the song has moved</span>}
          </span>
        </button>
      </SavedCard>
      {missingSong?.id === show.id && (
        <div role="alert" className="text-xs text-amber-400 space-y-1 break-words">
          <p>{missingSong.songName} is no longer where it was saved. Show the app where it is now.</p>
          <button type="button" disabled={busy} onClick={() => findSong(show.id, missingSong.next)} className={plainButtonClassName}>Find the song</button>
        </div>
      )}
    </div>
  );
}
