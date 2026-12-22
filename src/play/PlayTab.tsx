import { useRef, useState } from 'react';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { invoke } from '../invoke';
import { ColorPaletteEditor } from '../music/ColorPaletteEditor';
import { Instrument } from '../music/Instrument';
import { stopMusic, useLiveOutput } from '../music/liveOutput';
import { Choice, labelClassName, rowClassName, Slider, SmoothnessSlider } from '../music/MusicStyleSettings';
import { TouchControls } from '../music/TouchControls';
import { FASTEST, LAYOUTS, loadPlayChoices, MODES, PlayChoices, rememberPlayChoices, SLOWEST, speedOfTaps } from './playChoices';

/** A longer pause starts a new tempo. */
const LONGEST_TAP_GAP = 3000;
const COUNTED_TAPS = 8;

/** Plays the lights without music: colors that change by themselves, by hand, or both. */
export function PlayTab({ ip }: { ip: string }) {
  const live = useLiveOutput(ip);
  const [choices, setChoices] = useState(loadPlayChoices);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState('');
  const taps = useRef<number[]>([]);
  const plays = live.activity === 'play';

  const choose = (changed: Partial<PlayChoices>) => {
    const settings = { ...choices, ...changed };
    setChoices(settings);
    rememberPlayChoices(settings);
    if (plays) invoke('update_play', { settings }).catch(changeError => setError(String(changeError)));
  };

  const start = async () => {
    setError('');
    setStarting(true);
    try {
      await invoke('start_play', { req: { ip, settings: choices } });
    } catch (startError) {
      setError(String(startError));
    } finally {
      setStarting(false);
    }
  };
  const stop = () => { stopMusic(ip).catch(stopError => setError(String(stopError))); };

  const tap = () => {
    const now = performance.now();
    const earlier = taps.current;
    taps.current = earlier.length > 0 && now - earlier[earlier.length - 1] > LONGEST_TAP_GAP ? [now] : [...earlier, now].slice(-COUNTED_TAPS);
    const changes_per_minute = speedOfTaps(taps.current);
    if (changes_per_minute !== null) choose({ changes_per_minute });
  };

  return (
    <>
      <section aria-label="Play the lights" className="bg-zinc-900/50 rounded-xl p-4 space-y-3">
        {plays ? (
          <button type="button" onClick={stop} className="w-full py-2.5 text-sm font-medium rounded-lg bg-zinc-800 hover:bg-zinc-700">
            Stop
          </button>
        ) : (
          <button type="button" onClick={start} disabled={starting}
            className="w-full py-2.5 text-sm font-medium rounded-lg bg-violet-600 enabled:hover:bg-violet-500 disabled:opacity-50">
            Start
          </button>
        )}
        {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
        {!plays && live.musicMessage && <p role="status" className="text-xs text-amber-400">{live.musicMessage}</p>}
        <Instrument ip={ip} colors={choices.colors} isActive={plays}
          note={choices.mode === 'hold' ? 'A color stays until you play another.' : 'A color shows while you hold it and then fades.'} />
      </section>

      <section aria-label="Play settings" className="bg-zinc-900/50 rounded-xl p-4 space-y-4">
        <div className={rowClassName}>
          <span className={labelClassName}>Colors</span>
          <div className="flex-1 min-w-0">
            <ColorPaletteEditor colors={choices.colors} onChange={colors => choose({ colors })} />
          </div>
        </div>

        <div className={rowClassName}>
          <span className={labelClassName} id="play-mode">Change</span>
          <div className="flex-1 min-w-0 space-y-1.5">
            <div role="group" aria-labelledby="play-mode" className="flex flex-wrap gap-1">
              {(Object.keys(MODES) as PlayChoices['mode'][]).map(mode => (
                <Choice key={mode} label={MODES[mode].label} pressed={choices.mode === mode} onClick={() => choose({ mode })} />
              ))}
            </div>
            <p className="text-xs text-zinc-500">{MODES[choices.mode].description}</p>
          </div>
        </div>

        <div className={rowClassName}>
          <span className={labelClassName} id="play-layout">Strip</span>
          <div role="group" aria-labelledby="play-layout" className="flex flex-wrap gap-1">
            {(Object.keys(LAYOUTS) as PlayChoices['layout'][]).map(layout => (
              <Choice key={layout} label={LAYOUTS[layout]} pressed={choices.layout === layout} onClick={() => choose({ layout })} />
            ))}
          </div>
        </div>

        <div className="flex flex-wrap items-end gap-4">
          <Slider label="Speed" value={choices.changes_per_minute} lowest={SLOWEST} highest={FASTEST} disabled={choices.mode === 'hold'}
            format={value => `${value} colors a minute`} onChange={changes_per_minute => choose({ changes_per_minute })} />
          <button type="button" onClick={tap} disabled={choices.mode === 'hold'}
            className="px-3 py-2 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50">
            Tap the beat
          </button>
          <SmoothnessSlider value={choices.smoothness} onChange={smoothness => choose({ smoothness })} />
        </div>

        <TouchControls touch={choices.touch} onChange={touch => choose({ touch })} />
      </section>
    </>
  );
}
