import { useEffect, useState } from 'react';
import { invoke } from '../invoke';
import { LookButton, SavedCard } from '../components/LookCard';
import { ViewLogsLink } from '../components/ViewLogsLink';
import type { StripReading } from '../stripReading';
import { loadChoices, MusicLook, musicSettings, rememberChoices, soundSource, STYLE_LABELS, withLook } from './musicChoices';

/** Starts music with a ready-made or saved look, or changes the music that plays. */
export function MusicLooks({ ip, live }: { ip: string; live: StripReading['live'] }) {
  const [looks, setLooks] = useState<MusicLook[]>([]);
  const [choices, setChoices] = useState(loadChoices);
  const [busy, setBusy] = useState(false);
  const [loadProblem, setLoadProblem] = useState('');
  const [error, setError] = useState('');

  const load = () => invoke<{ looks: MusicLook[]; problem: string | null }>('list_music_looks')
    .then(list => { setLooks(list.looks); setLoadProblem(list.problem ?? ''); })
    .catch(listError => setLoadProblem(String(listError)));

  useEffect(() => { load(); }, []);

  const musicPlays = live.activity === 'music';
  const start = async (look: MusicLook) => {
    setError('');
    const newChoices = withLook(choices, look);
    const settings = musicSettings(newChoices);
    try {
      // Playing music goes on listening to what it listens to
      if (musicPlays) await invoke('update_music', { settings });
      else await invoke('start_music', { req: { ip, source: soundSource(newChoices), settings } });
      rememberChoices(newChoices);
      setChoices(newChoices);
    } catch (startError) {
      setError(String(startError));
    }
  };

  const change = async (command: string, request: Record<string, unknown>) => {
    setError('');
    setBusy(true);
    try {
      await invoke(command, request);
      return true;
    } catch (changeError) {
      setError(String(changeError));
      return false;
    } finally {
      await load();
      setBusy(false);
    }
  };

  const lookButton = (look: MusicLook) => (
    <LookButton name={look.name} word={STYLE_LABELS[look.settings.style]} colors={look.colors} onStart={() => start(look)}
      isMarked={musicPlays && JSON.stringify(withLook(choices, look)) === JSON.stringify(choices)} />
  );

  return (
    <section aria-label="Music looks">
      <h2 className="mb-1 text-sm text-zinc-400">Music looks</h2>
      <p className="mb-2 text-xs text-zinc-500">
        {choices.sourceKind === 'room' ? 'They listen to the room with the microphone.' : 'They follow what this computer plays.'} You can
        change that, and save your own looks, under Music in the Studio.
      </p>
      {loadProblem && <p role="alert" className="mb-2 text-xs text-red-400 break-words">{loadProblem} <ViewLogsLink /></p>}
      {error && <p role="alert" className="mb-2 text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
      <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
        {looks.map(look => (look.is_built_in ? <div key={look.id}>{lookButton(look)}</div> : (
          <SavedCard key={look.id} kind="music look" id={look.id} name={look.name} savedItems={looks} busy={busy}
            deletingNote="Playing music goes on."
            onRename={name => change('rename_music_look', { id: look.id, name })}
            onDelete={() => change('delete_music_look', { id: look.id })}>
            {lookButton(look)}
          </SavedCard>
        )))}
      </div>
    </section>
  );
}
