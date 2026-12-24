import { useEffect, useMemo, useState } from 'react';
import { invoke } from '../invoke';
import type { Scene } from '../useSceneLibrary';
import { chosenCombination, withChanged, withSource } from './colorCombinations';
import { ColorsSection } from './ColorsSection';
import { ColorSet, CUSTOM_COLORS, RANDOM_COLORS, RANDOM_SET, STRIP_COLORS } from './colorSets';
import { DetectSection } from './DetectSection';
import { Instrument } from './Instrument';
import { ListenSection, Microphone } from './ListenSection';
import { useLiveOutput } from './liveOutput';
import { MusicSection } from './MusicStyleSettings';
import { correctedRules, LightRule, loadChoices, MusicChoices, musicSettings, rememberChoices, soundSource, STYLE_LABELS } from './musicChoices';
import { ReactSection } from './ReactSection';

/** Lights the strip with the music. Everything is preselected, so that Start works at once. */
export function MusicTab({ ip, savedScenes, scenes }: {
  ip: string;
  /** Null until they have been listed. Their colors can be chosen as well. */
  savedScenes: Scene[] | null;
  /** Empty until they have been listed. One that was chosen in the Gallery is shown here as well. */
  scenes: Scene[];
}) {
  const live = useLiveOutput(ip);
  const [choices, setChoices] = useState(loadChoices);
  const [builtInSets, setBuiltInSets] = useState<ColorSet[] | null>(null);
  const chosen = chosenCombination(choices);
  const usedSources = choices.combinations.map(({ source }) => source).join('\n');
  const colorSets = useMemo<ColorSet[]>(() => {
    if (!builtInSets || !savedScenes) return [];
    const sets = [...builtInSets, STRIP_COLORS, ...savedScenes];
    const usedScenes = scenes.filter(scene => usedSources.split('\n').includes(scene.key) && !sets.some(set => set.key === scene.key));
    return [...sets, ...usedScenes];
  }, [builtInSets, savedScenes, scenes, usedSources]);
  const [microphones, setMicrophones] = useState<Microphone[]>([]);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState('');
  const [rulesMessage, setRulesMessage] = useState('');
  const [rulesError, setRulesError] = useState('');

  useEffect(() => {
    invoke<ColorSet[]>('music_color_sets').then(setBuiltInSets).catch(listError => setError(String(listError)));
    invoke<Microphone[]>('microphones').then(setMicrophones).catch(() => {});
  }, []);

  // A saved scene that was chosen and then deleted gives way to Disco
  useEffect(() => {
    const isPreset = chosen.source !== CUSTOM_COLORS && chosen.source !== RANDOM_COLORS;
    if (colorSets.length > 0 && scenes.length > 0 && isPreset && !colorSets.some(set => set.key === chosen.source)) {
      choose(withChanged(choices, { source: (colorSets.find(set => set.key === 'disco') ?? colorSets[0]).key }));
    }
  }, [colorSets, scenes, chosen.source]);

  const musicPlays = live.activity === 'music';
  const chosenSet = colorSets.find(set => set.key === chosen.source);
  const chosenColors = chosen.source === CUSTOM_COLORS ? chosen.colors : chosenSet?.colors ?? [];
  const ruleColorChoices = chosen.source === RANDOM_COLORS ? [] : chosenColors;
  // The app picks these colors itself, so the keys cannot show them
  const usesUnknownColors = chosen.source === RANDOM_COLORS || chosen.source === STRIP_COLORS.key;
  const choose = (changed: Partial<MusicChoices>, command: 'update_music' | 'change_music_look' = 'update_music') => {
    const newChoices = { ...choices, ...changed };
    setChoices(newChoices);
    rememberChoices(newChoices);
    if (!musicPlays) return;
    const report = (changeError: unknown) => setError(String(changeError));
    if ('sourceKind' in changed || 'microphoneId' in changed) {
      invoke('change_music_source', { source: soundSource(newChoices) }).catch(report);
    } else {
      // Another combination with Random gets colors of its own
      const next = chosenCombination(newChoices);
      if (next.id !== chosen.id && next.source === RANDOM_COLORS) command = 'change_music_look';
      invoke(command, { settings: musicSettings(newChoices) }).catch(report);
    }
  };

  const start = async (chosen: MusicChoices) => {
    setError('');
    setStarting(true);
    try {
      await invoke('start_music', { req: { ip, source: soundSource(chosen), settings: musicSettings(chosen) } });
    } catch (startError) {
      setError(String(startError));
    } finally {
      setStarting(false);
    }
  };

  const chooseMyRules = () => {
    setRulesMessage('');
    setRulesError('');
    if (choices.rules.length > 0) {
      choose({ use_rules: true });
      return;
    }
    invoke<{ rules: LightRule[]; message: string | null }>('rules_from_style', { settings: musicSettings({ ...choices, use_rules: false }) })
      .then(result => {
        choose({ rules: correctedRules(result.rules), use_rules: true });
        if (result.message) setRulesMessage(result.message);
      })
      .catch(problem => setRulesError(String(problem)));
  };

  /** Picks another style and fresh colors, and keeps the sliders and what the app listens to. */
  const surprise = () => {
    const styles = (Object.keys(STYLE_LABELS) as MusicChoices['style'][]).filter(style => style !== choices.style);
    const pick = <Item,>(items: Item[]) => items[Math.floor(Math.random() * items.length)];
    const picked = { ...withSource(choices, RANDOM_SET.name, RANDOM_SET.key), style: pick(styles), use_rules: false };
    choose(picked, 'change_music_look');
    if (!musicPlays) start({ ...choices, ...picked });
  };

  return (
    <>
      <ListenSection ip={ip} live={live} choices={choices} microphones={microphones} starting={starting} error={error}
        onChange={choose} onStart={() => start(choices)} onSurprise={surprise} />
      <DetectSection choices={choices} onChange={choose} />
      <ColorsSection choices={choices} colorSets={colorSets} musicPlays={musicPlays} onChange={choose} onNewRandom={() => choose({}, 'change_music_look')} />
      <ReactSection choices={choices} colors={ruleColorChoices} hasOneColor={!usesUnknownColors && chosenColors.length === 1}
        calming={live.held_back_share > 0.1} rulesMessage={rulesMessage} rulesError={rulesError}
        onChange={choose} onMyRules={chooseMyRules} />

      <MusicSection title="Play along" explanation="Play your own lights over the music.">
        <Instrument ip={ip} isActive={musicPlays} colors={chosenColors.length > 0 && !usesUnknownColors ? chosenColors : chosen.colors}
          note={`${usesUnknownColors ? 'The keys play My colors. ' : ''}A color shows over the music while you hold it and then fades.`} />
      </MusicSection>
    </>
  );
}
