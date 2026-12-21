import { useEffect, useMemo, useState } from 'react';
import { Sparkles } from 'lucide-react';
import { invoke } from '../invoke';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { segmentStyle } from '../segmentStyle';
import type { Scene } from '../useSceneLibrary';
import { SegmentColor } from '../segmentAnimation';
import { LightDelayCalibration } from './LightDelayCalibration';
import { stopMusic, useLiveOutput } from './liveOutput';
import { COLOR_REACTION_LABELS, loadChoices, MusicChoices, musicSettings, rememberChoices, soundSource, STYLE_LABELS } from './musicChoices';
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

const rowClassName = 'flex flex-col sm:flex-row sm:items-start gap-1 sm:gap-3';
const labelClassName = 'w-24 shrink-0 text-sm text-zinc-400 sm:pt-1.5';

function Choice({ label, pressed, onClick, children }: { label: string; pressed: boolean; onClick: () => void; children?: React.ReactNode }) {
  return (
    <button type="button" aria-pressed={pressed} onClick={onClick}
      className={`flex items-center gap-1.5 px-3 py-1.5 text-xs rounded-lg transition-colors ${pressed ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}>
      {label}{children}
    </button>
  );
}

function Slider({ label, value, onChange, disabled, note }: {
  label: string;
  value: number;
  onChange: (value: number) => void;
  disabled?: boolean;
  note?: string;
}) {
  return (
    <label className={`block flex-1 min-w-[140px] ${disabled ? 'opacity-50' : ''}`}>
      <span className="flex items-center justify-between gap-2 mb-2 text-sm text-zinc-400">
        <span>{label}{note && <span className="ml-1 text-xs text-zinc-500">({note})</span>}</span>
        <span className="font-medium text-violet-400">{value}%</span>
      </span>
      <input type="range" min="0" max="100" value={value} disabled={disabled} onChange={event => onChange(Number(event.target.value))}
        className="w-full disabled:cursor-not-allowed" />
    </label>
  );
}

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

  useEffect(() => {
    invoke<ColorSet[]>('music_color_sets').then(setBuiltInSets).catch(listError => setError(String(listError)));
    invoke<Microphone[]>('microphones').then(setMicrophones).catch(() => {});
  }, []);

  // A saved scene that was chosen and then deleted gives way to Disco
  useEffect(() => {
    if (colorSets.length > 0 && scenes.length > 0 && !colorSets.some(set => set.key === choices.colors)) {
      choose({ colors: (colorSets.find(set => set.key === 'disco') ?? colorSets[0]).key });
    }
  }, [colorSets, scenes]);

  const musicPlays = live.activity === 'music';
  const chosenSet = colorSets.find(set => set.key === choices.colors);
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

  /** Picks another style and other colors, and keeps the sliders and what the app listens to. */
  const surprise = () => {
    const styles = (Object.keys(STYLE_LABELS) as MusicChoices['style'][]).filter(style => style !== choices.style);
    // The colors on the strip would be no surprise
    const sets = colorSets.filter(set => set.key !== choices.colors && set.key !== STRIP_COLORS.key);
    const pick = <Item,>(items: Item[]) => items[Math.floor(Math.random() * items.length)];
    const picked = { style: pick(styles), colors: pick(sets).key };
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
          <div role="group" aria-labelledby="music-style" className="flex flex-wrap gap-1">
            {Object.entries(STYLE_LABELS).map(([style, label]) => (
              <Choice key={style} label={label} pressed={choices.style === style}
                onClick={() => choose({ style: style as MusicChoices['style'] })} />
            ))}
          </div>
        </div>

        <div className={rowClassName}>
          <span className={labelClassName} id="music-colors">Colors</span>
          <div role="group" aria-labelledby="music-colors" className="flex flex-wrap gap-1">
            {colorSets.map(set => (
              <Choice key={set.key} label={set.name} pressed={choices.colors === set.key} onClick={() => choose({ colors: set.key })}>
                {set.colors.length > 0 && (
                  <span aria-hidden="true" className="flex w-6 h-2 rounded overflow-hidden">
                    {set.colors.map((color, index) => <span key={index} className="flex-1" style={segmentStyle(color, 1)} />)}
                  </span>
                )}
              </Choice>
            ))}
          </div>
        </div>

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

        {(choices.color_reaction === 'follow_tone' || choices.color_reaction === 'follow_loudness') && (
          <div className="flex flex-wrap gap-4">
            <Slider label="Amount" value={choices.color_amount} onChange={color_amount => choose({ color_amount })} />
          </div>
        )}

        {chosenSet && chosenSet.key !== STRIP_COLORS.key && chosenSet.colors.length === 1 && (
          <p className="text-xs text-zinc-500">This set has only one color, so the colors cannot change.</p>
        )}

        <div className="flex flex-wrap gap-4">
          <Slider label="Sensitivity" value={choices.sensitivity} onChange={sensitivity => choose({ sensitivity })}
            disabled={choices.sourceKind === 'this_computer'}
            note={choices.sourceKind === 'this_computer' ? 'for the microphone' : undefined} />
          <Slider label="Strength" value={choices.strength} onChange={strength => choose({ strength })} />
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
          <button type="button" onClick={surprise} disabled={starting || colorSets.length === 0}
            className="flex flex-1 items-center justify-center gap-1.5 py-2.5 text-sm font-medium rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50">
            <Sparkles size={14} /> Surprise me
          </button>
        </div>
        <SaveMusicLook settings={musicSettings(choices)} />
        {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
        {live.activity !== 'music' && live.musicMessage && <p role="status" className="text-xs text-amber-400">{live.musicMessage}</p>}
      </section>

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
