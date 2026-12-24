import { useEffect, useState } from 'react';
import { invoke } from '../invoke';
import { LookButton, MenuCard, SavedCard } from '../components/LookCard';
import { withSource } from './colorCombinations';
import { RANDOM_SET } from './colorSets';
import {
  loadChoices, MusicChoices, MusicLook, musicSettings, rememberChoices, soundSource, STYLE_LABELS, styleLabel, withLook, withStyle,
} from './musicChoices';

/** The music looks, and what starts them or changes the music that plays. */
export function useMusicLooks(ip: string, musicPlays: boolean) {
  const [looks, setLooks] = useState<MusicLook[]>([]);
  const [choices, setChoices] = useState(loadChoices);
  const [busy, setBusy] = useState(false);
  const [loadProblem, setLoadProblem] = useState('');
  const [error, setError] = useState('');

  const load = () => invoke<{ looks: MusicLook[]; problem: string | null }>('list_music_looks')
    .then(list => { setLooks(list.looks); setLoadProblem(list.problem ?? ''); })
    .catch(listError => setLoadProblem(String(listError)));

  useEffect(() => { load(); }, []);

  const play = async (newChoices: MusicChoices) => {
    setError('');
    const settings = musicSettings(newChoices);
    try {
      // Playing music goes on listening to what it listens to
      if (musicPlays) await invoke('change_music_look', { settings });
      else await invoke('start_music', { req: { ip, source: soundSource(newChoices), settings } });
      rememberChoices(newChoices);
      setChoices(newChoices);
    } catch (startError) {
      setError(String(startError));
    }
  };

  return {
    looks,
    choices,
    busy,
    loadProblem,
    error,
    start: (look: MusicLook) => play(withLook(choices, look)),
    /** Picks another style and fresh colors, and keeps the sliders. */
    surprise: () => {
      const pick = <Item,>(items: Item[]) => items[Math.floor(Math.random() * items.length)];
      const styles = (Object.keys(STYLE_LABELS) as MusicChoices['style'][]).filter(style => style !== choices.style);
      return play({ ...choices, ...withSource(choices, RANDOM_SET.name, RANDOM_SET.key), ...withStyle(choices, pick(styles)), use_rules: false });
    },
    isPlaying: (look: MusicLook) => musicPlays && JSON.stringify(withLook(choices, look)) === JSON.stringify(choices),
    /** Renames or deletes a look, and tells whether it worked. */
    change: async (command: 'rename_music_look' | 'delete_music_look', request: Record<string, unknown>) => {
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
    },
  };
}

export function MusicLookCard({ look, musicLooks, onEdit }: {
  look: MusicLook;
  musicLooks: ReturnType<typeof useMusicLooks>;
  onEdit: () => void;
}) {
  const { looks, busy, start, isPlaying, change } = musicLooks;
  const actions = [{ label: 'Edit', onSelect: onEdit }];
  const button = (
    <LookButton name={look.name} word={styleLabel(look.settings)} colors={look.colors} onStart={() => start(look)} isMarked={isPlaying(look)} />
  );
  if (look.is_built_in) return <MenuCard name={look.name} actions={actions}>{button}</MenuCard>;
  return (
    <SavedCard kind="music look" id={look.id} name={look.name} savedItems={looks} busy={busy} actions={actions}
      deletingNote="Playing music goes on."
      onRename={name => change('rename_music_look', { id: look.id, name })}
      onDelete={() => change('delete_music_look', { id: look.id })}>
      {button}
    </SavedCard>
  );
}
