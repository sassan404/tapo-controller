import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Choice, RowLabel, rowClassName } from './MusicStyleSettings';
import { DetectSettings, HIGHEST_TEMPO, LOWEST_TEMPO, TempoSpeed } from './musicChoices';
import { HINTS } from './musicHints';
import { useSound } from './SoundMeter';

const SPEED_LABELS: Record<TempoSpeed, string> = { half: 'Half', as_found: 'As found', double: 'Double' };
/** After this long without a tap, a new count begins. */
const LONGEST_TAP_GAP_MILLISECONDS = 2000;
const TAPS_NEEDED = 4;
const REMEMBERED_TAPS = 8;

const buttonClassName = 'px-3 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 hover:bg-zinc-700 transition-colors disabled:opacity-50 disabled:cursor-not-allowed';

/** Corrects the tempo and the bar when the app counts them wrongly. */
export function TempoAndBarHelp({ detect, onChange, onError }: {
  detect: DetectSettings;
  onChange: (changed: Partial<DetectSettings>) => void;
  onError: (problem: string) => void;
}) {
  const { sound } = useSound();
  const taps = useRef<number[]>([]);
  const [tapCount, setTapCount] = useState(0);
  const forgetTaps = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(forgetTaps.current), []);

  const markBeat = (firstOfBar: boolean) => {
    onError('');
    invoke('mark_beat', { firstOfBar }).catch(problem => onError(String(problem)));
  };
  const tap = () => {
    const now = performance.now();
    taps.current = [...taps.current, now].slice(-REMEMBERED_TAPS);
    setTapCount(taps.current.length);
    clearTimeout(forgetTaps.current);
    forgetTaps.current = setTimeout(() => {
      taps.current = [];
      setTapCount(0);
    }, LONGEST_TAP_GAP_MILLISECONDS);
    if (taps.current.length < TAPS_NEEDED) return;
    const tempo = 60000 * (taps.current.length - 1) / (now - taps.current[0]);
    onChange({ own_tempo: Math.round(Math.min(HIGHEST_TEMPO, Math.max(LOWEST_TEMPO, tempo)) * 10) / 10, tempo_speed: 'as_found' });
    if (sound) markBeat(false);
  };
  const stillNeeded = TAPS_NEEDED - tapCount;
  const tempoWording = tapCount > 0 && stillNeeded > 0 ? `${stillNeeded} more`
    : detect.own_tempo !== null ? `${Math.round(detect.own_tempo)} BPM, tapped`
    : sound?.tempo ? `${Math.round(sound.tempo.beats_per_minute)} BPM` : '';

  return (
    <>
      <div className={rowClassName}>
        <RowLabel id="tempo-help" label="Tempo" hint={HINTS.tempoHelp} />
        <div role="group" aria-labelledby="tempo-help" className="flex flex-wrap items-center gap-1">
          {(Object.keys(SPEED_LABELS) as TempoSpeed[]).map(speed => (
            <Choice key={speed} label={SPEED_LABELS[speed]} pressed={detect.own_tempo === null && detect.tempo_speed === speed}
              onClick={() => onChange({ tempo_speed: speed, own_tempo: null })} />
          ))}
          {/* On press and not on release, as a tap should be in time */}
          <button type="button" className={`${buttonClassName} touch-manipulation ${detect.own_tempo !== null ? 'ring-1 ring-violet-500' : ''}`}
            onPointerDown={event => { if (event.button === 0) tap(); }}
            onKeyDown={event => { if (!event.repeat && (event.key === ' ' || event.key === 'Enter')) { event.preventDefault(); tap(); } }}>
            Tap the beat
          </button>
          <span role="status" className="ml-1 text-xs text-zinc-400">{tempoWording}</span>
        </div>
      </div>
      <div className={rowClassName}>
        <RowLabel id="bar-help" label="Bar" hint={HINTS.barHelp} />
        <div role="group" aria-labelledby="bar-help" className="flex flex-wrap items-center gap-1">
          {([3, 4] as const).map(beats => (
            <Choice key={beats} label={`${beats} beats`} pressed={detect.beats_per_bar === beats} onClick={() => onChange({ beats_per_bar: beats })} />
          ))}
          <button type="button" disabled={!sound} className={buttonClassName}
            onPointerDown={event => { if (event.button === 0) markBeat(true); }}
            onKeyDown={event => { if (!event.repeat && (event.key === ' ' || event.key === 'Enter')) { event.preventDefault(); markBeat(true); } }}>
            This is beat 1
          </button>
          <span className="ml-1 text-xs text-zinc-400">{sound?.beat_in_bar ? `Now: ${sound.beat_in_bar}` : ''}</span>
        </div>
      </div>
    </>
  );
}
