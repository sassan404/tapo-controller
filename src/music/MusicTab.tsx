import { useEffect, useMemo, useState } from 'react';
import { invoke } from '../invoke';
import type { SegmentColor } from '../segmentAnimation';
import type { Scene } from '../useSceneLibrary';
import { chosenCombination, withChanged, withSource } from './colorCombinations';
import { ColorsSection } from './ColorsSection';
import { ColorSet, CUSTOM_COLORS, RANDOM_COLORS, RANDOM_SET, STRIP_COLORS } from './colorSets';
import { DetectSection } from './DetectSection';
import { Instrument } from './Instrument';
import { ListenSection, Microphone } from './ListenSection';
import { useLiveOutput } from './liveOutput';
import { MusicSection } from './MusicStyleSettings';
import {
  correctedRules, LightRule, loadChoices, MAXIMUM_LIGHT_RULES, missingSideRules, MusicChoices, musicSettings, rememberChoices, soundSource, STYLE_LABELS, withStyle,
} from './musicChoices';
import { distinctLitColors } from './paletteColors';
import { ReactSection } from './ReactSection';

/** Lights the strip with the music. Everything is preselected, so that Start works at once. */
export function MusicTab({ ip, savedScenes, savedScenesKnown, scenes }: {
  ip: string;
  /** Null until they have been listed. Their colors can be chosen as well. */
  savedScenes: Scene[] | null;
  /** False when they could not be read, so that none seems deleted. */
  savedScenesKnown: boolean;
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
    if (savedScenesKnown && colorSets.length > 0 && scenes.length > 0 && isPreset && !colorSets.some(set => set.key === chosen.source)) {
      choose(withChanged(choices, { source: (colorSets.find(set => set.key === 'disco') ?? colorSets[0]).key }));
    }
  }, [colorSets, scenes, savedScenesKnown, chosen.source]);

  const musicPlays = live.activity === 'music';
  /** What the app plays with, asked again when it may have picked other colors. */
  const [playing, setPlaying] = useState<{ of: string; colors: SegmentColor[] } | null>(null);
  const [pickCount, setPickCount] = useState(0);
  const playingOf = `${chosen.id} ${chosen.source}`;
  const playingColors = musicPlays && playing?.of === playingOf ? playing.colors : [];
  useEffect(() => {
    if (!musicPlays || chosen.source === CUSTOM_COLORS) return;
    let stopped = false;
    invoke<SegmentColor[]>('playing_music_colors', { ip })
      .then(colors => { if (!stopped) setPlaying({ of: playingOf, colors }); })
      .catch(() => {});
    return () => { stopped = true; };
  }, [ip, musicPlays, playingOf, pickCount]);

  const chosenSet = colorSets.find(set => set.key === chosen.source);
  // Random and the colors on the strip are known only while they play
  const readyMadeColors = playingColors.length > 0 ? playingColors : chosenSet?.colors ?? [];
  const litColors = distinctLitColors(chosen.source === CUSTOM_COLORS ? chosen.colors : readyMadeColors);
  const choose = (changed: Partial<MusicChoices>, command: 'update_music' | 'change_music_look' = 'update_music', wantsFreshRandom = false) => {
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
      const freshRandom = wantsFreshRandom || (next.id !== chosen.id && next.source === RANDOM_COLORS);
      const request = invoke(command, command === 'update_music' ? { settings: musicSettings(newChoices), freshRandom } : { settings: musicSettings(newChoices) });
      const picksColors = freshRandom || command === 'change_music_look' || next.id !== chosen.id || next.source !== chosen.source;
      request.then(() => { if (picksColors) setPickCount(count => count + 1); }).catch(report);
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

  /** Plays My rules, which start as the chosen pattern, with a rule for each side of the sound if wanted. */
  const chooseMyRules = (lightsSides = false) => {
    setRulesMessage('');
    setRulesError('');
    const withSides = (rules: LightRule[]) => {
      const added = lightsSides ? [...rules, ...missingSideRules(rules)] : rules;
      return added.length <= MAXIMUM_LIGHT_RULES ? added : rules;
    };
    if (choices.use_rules || choices.rules.length > 0) {
      choose({ rules: withSides(choices.rules), use_rules: true });
      return;
    }
    invoke<{ rules: LightRule[]; message: string | null }>('rules_from_style', { settings: musicSettings({ ...choices, use_rules: false }) })
      .then(result => {
        choose({ rules: withSides(correctedRules(result.rules)), use_rules: true });
        if (result.message) setRulesMessage(result.message);
      })
      .catch(problem => setRulesError(String(problem)));
  };

  /** Picks another style and fresh colors, and keeps the sliders and what the app listens to. */
  const surprise = () => {
    const styles = (Object.keys(STYLE_LABELS) as MusicChoices['style'][]).filter(style => style !== choices.style);
    const pick = <Item,>(items: Item[]) => items[Math.floor(Math.random() * items.length)];
    const picked = { ...withSource(choices, RANDOM_SET.name, RANDOM_SET.key), ...withStyle(choices, pick(styles)), use_rules: false };
    choose(picked, 'change_music_look');
    if (!musicPlays) start({ ...choices, ...picked });
  };

  return (
    <>
      <ListenSection ip={ip} live={live} choices={choices} microphones={microphones} starting={starting} error={error}
        onChange={choose} onStart={() => start(choices)} onSurprise={surprise} />
      <DetectSection choices={choices} onChange={choose} />
      <ColorsSection choices={choices} colorSets={colorSets} playingColors={playingColors} musicPlays={musicPlays}
        onChange={choose} onNewRandom={() => choose({}, 'update_music', true)} />
      <ReactSection choices={choices} colors={litColors} hasOneColor={litColors.length === 1} musicPlays={musicPlays}
        calming={live.held_back_share > 0.1} rulesMessage={rulesMessage} rulesError={rulesError}
        onChange={choose} onStyle={style => { setRulesMessage(''); choose({ ...withStyle(choices, style), use_rules: false }); }}
        onMyRules={() => chooseMyRules()} onLightSides={() => chooseMyRules(true)} />

      <MusicSection title="Play along" explanation="Play your own lights over the music.">
        <Instrument ip={ip} isActive={musicPlays} colors={litColors}
          note="A color shows over the music while you hold it and then fades." />
      </MusicSection>
    </>
  );
}
