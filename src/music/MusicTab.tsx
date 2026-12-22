import { useEffect, useMemo, useState } from 'react';
import { Sparkles } from 'lucide-react';
import { invoke } from '../invoke';
import { ViewLogsLink } from '../components/ViewLogsLink';
import type { Scene } from '../useSceneLibrary';
import { SegmentColor } from '../segmentAnimation';
import { BeatGraph } from './BeatGraph';
import { ColorPaletteEditor } from './ColorPaletteEditor';
import { LightDelayCalibration } from './LightDelayCalibration';
import { PresetSelect } from './PresetSelect';
import { stopMusic, useLiveOutput } from './liveOutput';
import { Choice, labelClassName, MusicStyleSettings, rowClassName, Slider, StyleChoice } from './MusicStyleSettings';
import {
  BEAT_SOUND_LABELS, BeatLine, COLOR_REACTION_LABELS, correctedRules, DEFAULT_BEAT_LINE, DEFAULT_FLASH_SHAPE,
  FlashShape, LightRule, loadChoices, MusicChoices, musicSettings, rememberChoices, soundSource, STYLE_LABELS,
} from './musicChoices';
import { RuleEditor } from './RuleEditor';
import { SaveMusicLook } from './SaveMusicLook';
import { SoundMeter } from './SoundMeter';

interface Microphone {
  id: string;
  name: string;
}

interface ColorSet {
  key: string;
  name: string;
  colors: SegmentColor[];
}

const STRIP_COLORS: ColorSet = { key: 'on_the_strip_now', name: 'On the strip now', colors: [] };
const CUSTOM_COLORS = 'custom';
const RANDOM_COLORS = 'random';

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
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [error, setError] = useState('');
  const [rulesMessage, setRulesMessage] = useState('');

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
  const chosenSet = colorSets.find(set => set.key === choices.colors);
  const chosenColors = choices.colors === CUSTOM_COLORS ? choices.custom_colors : chosenSet?.colors ?? [];
  const ruleColorChoices = choices.colors === RANDOM_COLORS ? [] : chosenColors;
  const presetKey = colorSets.some(set => set.key === choices.colors) ? choices.colors : '';
  const choose = (changed: Partial<MusicChoices>, command: 'update_music' | 'change_music_look' = 'update_music') => {
    const newChoices = { ...choices, ...changed };
    setChoices(newChoices);
    rememberChoices(newChoices);
    if (!musicPlays) return;
    const report = (changeError: unknown) => setError(String(changeError));
    if ('sourceKind' in changed || 'microphoneId' in changed) {
      invoke('change_music_source', { source: soundSource(newChoices) }).catch(report);
    } else {
      invoke(command, { settings: musicSettings(newChoices) }).catch(report);
    }
  };

  const setBeatLine = (changed: Partial<BeatLine>) => {
    const current = choices.beat_line ?? DEFAULT_BEAT_LINE;
    choose({
      beat_line: {
        threshold: changed.threshold ?? current.threshold,
        shortest_gap_milliseconds: changed.shortest_gap_milliseconds ?? current.shortest_gap_milliseconds,
        sounds: changed.sounds ?? current.sounds,
      },
    });
  };

  const setFlashShape = (changed: Partial<FlashShape>) => {
    const current = choices.flash_shape ?? DEFAULT_FLASH_SHAPE;
    choose({
      flash_shape: {
        rise_milliseconds: changed.rise_milliseconds ?? current.rise_milliseconds,
        hold_milliseconds: changed.hold_milliseconds ?? current.hold_milliseconds,
        fade_milliseconds: changed.fade_milliseconds ?? current.fade_milliseconds,
      },
    });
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
    if (choices.rules.length > 0) {
      choose({ use_rules: true });
      return;
    }
    setError('');
    invoke<{ rules: LightRule[]; message: string | null }>('rules_from_style', { settings: musicSettings({ ...choices, use_rules: false }) })
      .then(result => {
        choose({ rules: correctedRules(result.rules), use_rules: true });
        if (result.message) setRulesMessage(result.message);
      })
      .catch(rulesError => setError(String(rulesError)));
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
      <section aria-label="Music" className="bg-zinc-900/50 rounded-xl p-4 space-y-4">
        <div className={rowClassName}>
          <span className={labelClassName} id="listen-to">Listen to</span>
          <div role="radiogroup" aria-labelledby="listen-to" className="flex flex-wrap gap-x-4 gap-y-1 text-sm sm:pt-1.5">
            <label className="flex items-center gap-1.5">
              <input type="radio" name="sound-source" checked={choices.sourceKind === 'this_computer'}
                onChange={() => choose({ sourceKind: 'this_computer' })} />
              This computer
            </label>
            <label className="flex items-center gap-1.5">
              <input type="radio" name="sound-source" checked={choices.sourceKind === 'room'}
                onChange={() => choose({ sourceKind: 'room' })} />
              Room
            </label>
          </div>
        </div>

        <div className={rowClassName}>
          <span className={labelClassName}>Sound</span>
          <div className="flex-1 min-w-0">
            {musicPlays ? <SoundMeter /> : <p className="text-xs text-zinc-500 sm:pt-2">The app listens only while the music runs.</p>}
          </div>
        </div>

        <div className={rowClassName}>
          <span className={labelClassName} id="music-style">Style</span>
          <div role="group" aria-labelledby="music-style" className="flex flex-wrap gap-1.5">
            {Object.keys(STYLE_LABELS).map(style => (
              <StyleChoice key={style} style={style as MusicChoices['style']} pressed={!choices.use_rules && choices.style === style}
                onClick={() => choose({ style: style as MusicChoices['style'], use_rules: false })} />
            ))}
            <button type="button" aria-pressed={choices.use_rules} onClick={chooseMyRules}
              className={`flex min-w-[112px] flex-1 flex-col items-start rounded-lg px-3 py-2 text-left transition-colors ${choices.use_rules ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}>
              <span className="text-xs font-medium">My rules</span>
              <span className={`mt-1 text-[10px] leading-tight ${choices.use_rules ? 'text-violet-100' : 'text-zinc-500'}`}>Your own sound → light rules.</span>
            </button>
          </div>
        </div>

        {choices.use_rules ? (
          <RuleEditor rules={choices.rules} onChange={rules => choose({ rules })}
            colorChoices={ruleColorChoices} colorCountHint={choices.colors === RANDOM_COLORS ? 4 : undefined}
            calming={live.held_back_share > 0.1} />
        ) : (
          <MusicStyleSettings choices={choices} onChange={changed => choose(changed)} />
        )}

        <div className={rowClassName}>
          <span className={labelClassName} id="music-colors">Colors</span>
          <div className="flex-1 min-w-0 space-y-3">
            <div role="group" aria-labelledby="music-colors" className="flex flex-wrap gap-1">
              <Choice label="My colors" pressed={choices.colors === CUSTOM_COLORS}
                onClick={() => choose({ colors: CUSTOM_COLORS })} />
              <Choice label="Random" pressed={choices.colors === RANDOM_COLORS} onClick={chooseRandom} />
            </div>
            {choices.colors === CUSTOM_COLORS && (
              <ColorPaletteEditor colors={choices.custom_colors}
                onChange={custom_colors => choose({ colors: CUSTOM_COLORS, custom_colors })} />
            )}
            {choices.colors === RANDOM_COLORS && (
              <p className="text-xs text-zinc-500">
                The app picks colors that suit each other when the music starts, or when you pick Random again while it plays.
              </p>
            )}
            <div className="space-y-1">
              <span className="block text-xs text-zinc-500">Or use a preset</span>
              <PresetSelect sets={colorSets} value={presetKey} onChange={key => choose({ colors: key })} />
            </div>
          </div>
        </div>

        <div className={rowClassName}>
          <span className={labelClassName}>Extras</span>
          <div className="flex-1 min-w-0 space-y-1.5">
            <div role="group" aria-label="Music color extras" className="flex flex-wrap gap-1">
              <Choice label="Only my colors" pressed={choices.strict_colors}
                onClick={() => choose({ strict_colors: !choices.strict_colors })} />
              <Choice label="White flash on beats" pressed={!choices.strict_colors && choices.white_flash}
                onClick={() => {
                  if (choices.strict_colors) choose({ strict_colors: false, white_flash: true });
                  else choose({ white_flash: !choices.white_flash });
                }} />
              <Choice label="Tint beats to the note" pressed={!choices.strict_colors && choices.note_tint}
                onClick={() => {
                  if (choices.strict_colors) choose({ strict_colors: false, note_tint: true });
                  else choose({ note_tint: !choices.note_tint });
                }} />
            </div>
            <p className="text-xs text-zinc-500">
              {choices.strict_colors
                ? 'Only the selected colors are shown: only which color is where and the brightness change.'
                : 'White flash and note tint may add white or note colours outside your selected palette.'}
            </p>
          </div>
        </div>

        {!choices.use_rules && choices.style !== 'wave' && (
          <>
            <div className={rowClassName}>
              <span className={labelClassName} id="music-color-change">Color change</span>
              <div role="group" aria-labelledby="music-color-change" className="flex flex-wrap gap-1">
                {Object.entries(COLOR_REACTION_LABELS).map(([reaction, label]) => (
                  <Choice key={reaction} label={label} pressed={choices.color_reaction === reaction}
                    onClick={() => choose({ color_reaction: reaction as MusicChoices['color_reaction'] })} />
                ))}
              </div>
            </div>

            {choices.color_reaction === 'next_color_on_beat' && (
              <div className={rowClassName}>
                <span className={labelClassName}>Every</span>
                <div role="group" aria-label="Beats per color change" className="flex flex-wrap gap-1">
                  {([1, 2, 4] as const).map(beats => (
                    <Choice key={beats} label={`${beats} ${beats === 1 ? 'beat' : 'beats'}`} pressed={choices.beats_per_color === beats}
                      onClick={() => choose({ beats_per_color: beats })} />
                  ))}
                </div>
              </div>
            )}

            {(choices.color_reaction === 'follow_tone' || choices.color_reaction === 'follow_loudness'
              || choices.color_reaction === 'notes_as_light' || choices.color_reaction === 'notes_from_colors'
              || choices.color_reaction === 'follow_mood') && (
              <div className="flex flex-wrap gap-4">
                <Slider label="Amount" value={choices.color_amount} onChange={color_amount => choose({ color_amount })} />
              </div>
            )}
          </>
        )}

        {!choices.use_rules && choices.colors !== STRIP_COLORS.key && choices.colors !== RANDOM_COLORS
          && chosenColors.length === 1 && (
          <p className="text-xs text-zinc-500">This palette has only one color, so the colors cannot change.</p>
        )}

        <div className="flex flex-wrap gap-4">
          <Slider label="Sensitivity" value={choices.sensitivity} onChange={sensitivity => choose({ sensitivity })}
            disabled={choices.sourceKind === 'this_computer'}
            note={choices.sourceKind === 'this_computer' ? 'for the microphone' : undefined} />
          <Slider label="Strength" value={choices.strength} onChange={strength => choose({ strength })} />
          {choices.use_rules && (
            <Slider label="Hit strength" value={choices.hit_threshold} lowest={1.5} highest={12} step={0.1}
              format={value => `${value.toFixed(1)}×`} note="higher means fewer hits"
              onChange={hit_threshold => choose({ hit_threshold })} />
          )}
        </div>

        <div className="flex gap-2">
          {musicPlays ? (
            <button type="button" onClick={() => stopMusic(ip)}
              className="flex-1 py-2.5 text-sm font-medium rounded-lg bg-zinc-800 hover:bg-zinc-700">
              Stop
            </button>
          ) : (
            <button type="button" onClick={() => start(choices)} disabled={starting}
              className="flex-1 py-2.5 text-sm font-medium rounded-lg bg-violet-600 enabled:hover:bg-violet-500 disabled:opacity-50">
              Start
            </button>
          )}
          <button type="button" onClick={surprise} disabled={starting}
            className="flex flex-1 items-center justify-center gap-1.5 py-2.5 text-sm font-medium rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50">
            <Sparkles size={14} /> Surprise me
          </button>
        </div>
        <SaveMusicLook settings={musicSettings(choices)} />
        {rulesMessage && <p role="status" className="text-xs text-amber-400">{rulesMessage}</p>}
        {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
        {live.activity !== 'music' && live.musicMessage && <p role="status" className="text-xs text-amber-400">{live.musicMessage}</p>}
      </section>

      <details className="bg-zinc-900/50 rounded-xl p-4" onToggle={event => setAdvancedOpen(event.currentTarget.open)}>
        <summary className="text-sm text-zinc-400 cursor-pointer">Advanced: beats and flashes</summary>
        <div className="mt-3 space-y-4">
          {musicPlays ? (
            <BeatGraph open={advancedOpen} beatLine={choices.beat_line}
              onThresholdChange={threshold => setBeatLine({ threshold })} />
          ) : (
            <p className="text-xs text-zinc-500">The graph appears when the music plays.</p>
          )}

          <div className={rowClassName}>
            <span className={labelClassName} id="beat-mode">Beats</span>
            <div role="group" aria-labelledby="beat-mode" className="flex flex-wrap gap-1">
              <Choice label="Automatic" pressed={choices.beat_line === null}
                onClick={() => choose({ beat_line: null })} />
              <Choice label="My line" pressed={choices.beat_line !== null}
                onClick={() => choose({ beat_line: choices.beat_line ?? { ...DEFAULT_BEAT_LINE } })} />
            </div>
          </div>

          <label className="flex items-center gap-2 text-sm text-zinc-300">
            <input type="checkbox" checked={choices.drum_beats}
              onChange={event => choose({ drum_beats: event.target.checked })} />
            Find beats in the drums only
          </label>

          {choices.beat_line && (
            <>
              <div className={rowClassName}>
                <span className={labelClassName} id="beat-listen">Listen for</span>
                <div role="group" aria-labelledby="beat-listen" className="flex flex-wrap gap-1">
                  {Object.entries(BEAT_SOUND_LABELS).map(([sounds, label]) => (
                    <Choice key={sounds} label={label} pressed={choices.beat_line?.sounds === sounds}
                      onClick={() => setBeatLine({ sounds: sounds as BeatLine['sounds'] })} />
                  ))}
                </div>
              </div>
              <div className="flex flex-wrap gap-4">
                <Slider label="Shortest gap" value={choices.beat_line.shortest_gap_milliseconds}
                  lowest={400} highest={2000} step={50} format={value => `${value} ms`}
                  onChange={shortest_gap_milliseconds => setBeatLine({ shortest_gap_milliseconds })} />
              </div>
            </>
          )}

          <p className="text-xs text-zinc-500">
            {choices.beat_line === null
              ? 'The app finds the beats and predicts them when the tempo is steady.'
              : 'Only hits above your line count. The lights can follow slightly later.'}
          </p>

          {!choices.use_rules && choices.style === 'pulse' && (
            <>
              <div className={rowClassName}>
                <span className={labelClassName} id="flash-every">Flash</span>
                <div role="group" aria-labelledby="flash-every" className="flex flex-wrap gap-1">
                  {([1, 2, 4] as const).map(beats => (
                    <Choice key={beats} label={`${beats} ${beats === 1 ? 'beat' : 'beats'}`}
                      pressed={choices.beats_per_flash === beats}
                      onClick={() => choose({ beats_per_flash: beats })} />
                  ))}
                </div>
              </div>
              <div className={rowClassName}>
                <span className={labelClassName} id="flash-shape">Flash shape</span>
                <div role="group" aria-labelledby="flash-shape" className="flex flex-wrap gap-1">
                  <Choice label="Automatic" pressed={choices.flash_shape === null}
                    onClick={() => choose({ flash_shape: null })} />
                  <Choice label="Custom" pressed={choices.flash_shape !== null}
                    onClick={() => choose({ flash_shape: choices.flash_shape ?? { ...DEFAULT_FLASH_SHAPE } })} />
                </div>
              </div>
              {choices.flash_shape && (
                <div className="flex flex-wrap gap-4">
                  <Slider label="Rise" value={choices.flash_shape.rise_milliseconds}
                    lowest={0} highest={500} step={50} format={value => `${value} ms`}
                    onChange={rise_milliseconds => setFlashShape({ rise_milliseconds })} />
                  <Slider label="Hold" value={choices.flash_shape.hold_milliseconds}
                    lowest={0} highest={500} step={50} format={value => `${value} ms`}
                    onChange={hold_milliseconds => setFlashShape({ hold_milliseconds })} />
                  <Slider label="Fade" value={choices.flash_shape.fade_milliseconds}
                    lowest={100} highest={2000} step={50} format={value => `${value} ms`}
                    onChange={fade_milliseconds => setFlashShape({ fade_milliseconds })} />
                </div>
              )}
            </>
          )}

          {!choices.use_rules && choices.style !== 'pulse' && choices.style !== 'wave' && choices.style !== 'ripple'
            && choices.color_reaction !== 'next_color_on_beat' && (
            <p className="text-xs text-zinc-500">Beats do not change the lights with this style and color change.</p>
          )}
          {choices.sourceKind === 'room' && (
            <p className="text-xs text-zinc-500">Sensitivity also decides whether the music is heard.</p>
          )}
        </div>
      </details>

      <details className="bg-zinc-900/50 rounded-xl p-4">
        <summary className="text-sm text-zinc-400 cursor-pointer">More: light delay, microphone</summary>
        <div className="mt-3 space-y-4">
          <label className="block text-sm text-zinc-400">
            Microphone for Room
            <select value={choices.microphoneId} onChange={event => choose({ microphoneId: event.target.value })}
              className="mt-1 w-full px-2 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200">
              <option value="">Default microphone</option>
              {microphones.map(microphone => <option key={microphone.id} value={microphone.id}>{microphone.name}</option>)}
            </select>
          </label>
          <LightDelayCalibration ip={ip} running={live.musicRunning} onStart={() => invoke('start_calibration', { req: { ip } })} />
          {live.musicRunning && (
            <p className="text-xs text-zinc-500">Stop the music to start the click.</p>
          )}
        </div>
      </details>
    </>
  );
}
