import { useEffect, useMemo, useState } from 'react';
import { invoke } from '../invoke';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { segmentStyle } from '../segmentStyle';
import type { Scene } from '../useSceneLibrary';
import { SegmentColor } from '../segmentAnimation';
import { LightDelayCalibration } from './LightDelayCalibration';
import { stopMusic, useLiveOutput } from './liveOutput';
import { SoundMeter, SoundSource } from './SoundMeter';

interface Microphone {
  id: string;
  name: string;
}

interface ColorSet {
  key: string;
  name: string;
  colors: SegmentColor[];
}

interface MusicChoices {
  sourceKind: SoundSource['kind'];
  /** Empty for the default microphone. */
  microphoneId: string;
  style: keyof typeof STYLE_LABELS;
  colors: string;
  /** 0 to 100. */
  sensitivity: number;
  strength: number;
}

const STYLE_LABELS = { pulse: 'Pulse', level: 'Level', flow: 'Flow', spectrum: 'Spectrum' };
const STRIP_COLORS: ColorSet = { key: 'on_the_strip_now', name: 'On the strip now', colors: [] };
const CHOICES_KEY = 'music-choices';
const DEFAULT_CHOICES: MusicChoices = {
  sourceKind: 'this_computer', microphoneId: '', style: 'pulse', colors: 'disco', sensitivity: 50, strength: 70,
};

function loadChoices(): MusicChoices {
  try {
    return { ...DEFAULT_CHOICES, ...JSON.parse(localStorage.getItem(CHOICES_KEY) ?? '{}') };
  } catch {
    return DEFAULT_CHOICES;
  }
}

function soundSource({ sourceKind, microphoneId }: MusicChoices): SoundSource {
  return sourceKind === 'room' ? { kind: 'room', microphone_id: microphoneId || null } : { kind: 'this_computer' };
}

function settings({ style, colors, sensitivity, strength }: MusicChoices) {
  return { style, colors, sensitivity: sensitivity / 100, strength: strength / 100 };
}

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

function Slider({ label, value, onChange }: { label: string; value: number; onChange: (value: number) => void }) {
  return (
    <label className="block flex-1 min-w-[140px]">
      <span className="flex items-center justify-between mb-2 text-sm text-zinc-400">
        {label} <span className="font-medium text-violet-400">{value}%</span>
      </span>
      <input type="range" min="0" max="100" value={value} onChange={event => onChange(Number(event.target.value))} className="w-full" />
    </label>
  );
}

/** Lights the strip with the music. Everything is preselected, so that Start works at once. */
export function MusicTab({ ip, savedScenes }: {
  ip: string;
  /** Null until they have been listed. Their colors can be chosen as well. */
  savedScenes: Scene[] | null;
}) {
  const live = useLiveOutput(ip);
  const [choices, setChoices] = useState(loadChoices);
  const [builtInSets, setBuiltInSets] = useState<ColorSet[] | null>(null);
  const colorSets = useMemo<ColorSet[]>(
    () => (builtInSets && savedScenes ? [...builtInSets, STRIP_COLORS, ...savedScenes] : []), [builtInSets, savedScenes]);
  const [microphones, setMicrophones] = useState<Microphone[]>([]);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    invoke<ColorSet[]>('music_color_sets').then(setBuiltInSets).catch(listError => setError(String(listError)));
    invoke<Microphone[]>('microphones').then(setMicrophones).catch(() => {});
  }, []);

  // A saved scene that was chosen and then deleted gives way to the first built-in set
  useEffect(() => {
    if (colorSets.length > 0 && !colorSets.some(set => set.key === choices.colors)) choose({ colors: colorSets[0].key });
  }, [colorSets]);

  const choose = (changed: Partial<MusicChoices>) => {
    const newChoices = { ...choices, ...changed };
    setChoices(newChoices);
    localStorage.setItem(CHOICES_KEY, JSON.stringify(newChoices));
    if (!live.musicRunning) return;
    const report = (changeError: unknown) => setError(String(changeError));
    if ('sourceKind' in changed || 'microphoneId' in changed) {
      invoke('change_music_source', { source: soundSource(newChoices) }).catch(report);
    } else {
      invoke('update_music', { settings: settings(newChoices) }).catch(report);
    }
  };

  const start = async () => {
    setError('');
    setStarting(true);
    try {
      await invoke('start_music', { req: { ip, source: soundSource(choices), settings: settings(choices) } });
    } catch (startError) {
      setError(String(startError));
    } finally {
      setStarting(false);
    }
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
            {live.musicRunning ? <SoundMeter /> : <p className="text-xs text-zinc-500 sm:pt-2">The app listens only while the music runs.</p>}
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

        <div className="flex flex-wrap gap-4">
          <Slider label="Sensitivity" value={choices.sensitivity} onChange={sensitivity => choose({ sensitivity })} />
          <Slider label="Strength" value={choices.strength} onChange={strength => choose({ strength })} />
        </div>

        {live.musicRunning ? (
          <button type="button" onClick={() => stopMusic(ip)}
            className="w-full py-2.5 text-sm font-medium rounded-lg bg-zinc-800 hover:bg-zinc-700">
            Stop
          </button>
        ) : (
          <button type="button" onClick={start} disabled={starting}
            className="w-full py-2.5 text-sm font-medium rounded-lg bg-violet-600 enabled:hover:bg-violet-500 disabled:opacity-50">
            Start
          </button>
        )}
        {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
        {!live.running && live.musicMessage && <p role="status" className="text-xs text-amber-400">{live.musicMessage}</p>}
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
