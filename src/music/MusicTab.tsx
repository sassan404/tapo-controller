import { useEffect, useMemo, useState } from 'react';
import { invoke } from '../invoke';
import type { Scene } from '../useSceneLibrary';
import { ColorsSection } from './ColorsSection';
import { ColorSet, CUSTOM_COLORS, RANDOM_COLORS, STRIP_COLORS } from './colorSets';
import { DetectSection } from './DetectSection';
import { Instrument } from './Instrument';
import { ListenSection, Microphone } from './ListenSection';
import { useLiveOutput } from './liveOutput';
import { MusicSection } from './MusicStyleSettings';
import { correctedRules, LightRule, loadChoices, MusicChoices, musicSettings, rememberChoices, soundSource, STYLE_LABELS } from './musicChoices';
import { ReactSection } from './ReactSection';
import { useListening } from './useListening';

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
  const colorSets = useMemo<ColorSet[]>(() => {
    if (!builtInSets || !savedScenes) return [];
    const sets = [...builtInSets, STRIP_COLORS, ...savedScenes];
    const chosenScene = scenes.find(scene => scene.key === choices.colors);
    return chosenScene && !sets.some(set => set.key === chosenScene.key) ? [...sets, chosenScene] : sets;
  }, [builtInSets, savedScenes, scenes, choices.colors]);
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
    const isPreset = choices.colors !== CUSTOM_COLORS && choices.colors !== RANDOM_COLORS;
    if (colorSets.length > 0 && scenes.length > 0 && isPreset && !colorSets.some(set => set.key === choices.colors)) {
      choose({ colors: (colorSets.find(set => set.key === 'disco') ?? colorSets[0]).key });
    }
  }, [colorSets, scenes]);

  const musicPlays = live.activity === 'music';
  const { isListening, setUsesMicrophone } = useListening(choices, musicPlays, setError);
  const chosenSet = colorSets.find(set => set.key === choices.colors);
  const chosenColors = choices.colors === CUSTOM_COLORS ? choices.custom_colors : chosenSet?.colors ?? [];
  const ruleColorChoices = choices.colors === RANDOM_COLORS ? [] : chosenColors;
  // The app picks these colors itself, so the keys cannot show them
  const usesUnknownColors = choices.colors === RANDOM_COLORS || choices.colors === STRIP_COLORS.key;
  const choose = (changed: Partial<MusicChoices>, command: 'update_music' | 'change_music_look' = 'update_music') => {
    const newChoices = { ...choices, ...changed };
    setChoices(newChoices);
    rememberChoices(newChoices);
    const report = (changeError: unknown) => setError(String(changeError));
    if (!musicPlays) {
      if (isListening) invoke('update_listening', { settings: musicSettings(newChoices) }).catch(report);
      return;
    }
    if ('sourceKind' in changed || 'microphoneId' in changed) {
      invoke('change_music_source', { source: soundSource(newChoices) }).catch(report);
    } else {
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

  const chooseRandom = () => {
    if (choices.colors !== RANDOM_COLORS || !musicPlays) {
      choose({ colors: RANDOM_COLORS });
      return;
    }
    // Picking Random again while it plays picks fresh colors
    const newChoices = { ...choices, colors: RANDOM_COLORS };
    setChoices(newChoices);
    rememberChoices(newChoices);
    invoke('change_music_look', { settings: musicSettings(newChoices) }).catch(changeError => setError(String(changeError)));
  };

  /** Picks another style and fresh colors, and keeps the sliders and what the app listens to. */
  const surprise = () => {
    const styles = (Object.keys(STYLE_LABELS) as MusicChoices['style'][]).filter(style => style !== choices.style);
    const pick = <Item,>(items: Item[]) => items[Math.floor(Math.random() * items.length)];
    const picked = { style: pick(styles), colors: RANDOM_COLORS, use_rules: false };
    choose(picked, 'change_music_look');
    if (!musicPlays) start({ ...choices, ...picked });
  };

  return (
    <>
      <ListenSection ip={ip} live={live} choices={choices} microphones={microphones} starting={starting} error={error}
        isListening={isListening}
        onListen={setUsesMicrophone} onChange={choose} onStart={() => start(choices)} onSurprise={surprise} />
      <DetectSection choices={choices} hearsSound={musicPlays || isListening} onChange={choose} />
      <ColorsSection choices={choices} colorSets={colorSets} onChange={choose} onRandom={chooseRandom} />
      <ReactSection choices={choices} colors={ruleColorChoices} hasOneColor={!usesUnknownColors && chosenColors.length === 1}
        calming={live.held_back_share > 0.1} rulesMessage={rulesMessage} rulesError={rulesError}
        onChange={choose} onMyRules={chooseMyRules} />

      <MusicSection title="Play along" explanation="Play your own lights over the music.">
        <Instrument ip={ip} isActive={musicPlays} colors={chosenColors.length > 0 && !usesUnknownColors ? chosenColors : choices.custom_colors}
          note={`${usesUnknownColors ? 'The keys play My colors. ' : ''}A color shows over the music while you hold it and then fades.`} />
      </MusicSection>
    </>
  );
}
