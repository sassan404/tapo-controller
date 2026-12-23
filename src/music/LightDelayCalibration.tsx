import { useEffect, useId, useRef, useState } from 'react';
import { invoke } from '../invoke';
import { Hint } from '../components/Hint';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { HINTS } from './musicHints';

const MAXIMUM_LIGHT_DELAY_MILLISECONDS = 500;

/** Lines up a click every 2 seconds with a gentle flash, and keeps the delay for this strip. */
export function LightDelayCalibration({ ip, running, onStart }: {
  ip: string;
  /** Whether the strip plays anything now, which Stop ends. */
  running: boolean;
  onStart: () => Promise<void>;
}) {
  const [milliseconds, setMilliseconds] = useState<number | null>(null);
  const [error, setError] = useState('');
  const sliderId = useId();
  const slider = useRef<HTMLInputElement>(null);

  useEffect(() => {
    invoke<number>('light_delay', { req: { ip } }).then(setMilliseconds).catch(() => {});
  }, [ip]);

  // Saved on release or per key press, which is the browser's change event
  useEffect(() => {
    const input = slider.current;
    if (!input) return;
    const save = () => invoke('set_light_delay', { req: { ip, milliseconds: Number(input.value) }, save: true })
      .catch(saveError => setError(`Saving the light delay failed: ${saveError}`));
    input.addEventListener('change', save);
    return () => input.removeEventListener('change', save);
  });

  const change = (value: number) => {
    setMilliseconds(value);
    invoke('set_light_delay', { req: { ip, milliseconds: value }, save: false }).catch(() => {});
  };

  const start = async () => {
    setError('');
    try {
      await onStart();
    } catch (startError) {
      setError(String(startError));
    }
  };

  return (
    <div className="space-y-2">
      <p className="text-xs text-zinc-400">
        Plays a click every 2 seconds and flashes the strip gently. Move the slider until both come together.
      </p>
      <button type="button" onClick={start} disabled={running}
        className="px-3 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50">
        Start the click
      </button>
      {milliseconds !== null && (
        <div>
          <div className="flex items-center gap-1.5 mb-2 text-sm text-zinc-400">
            <label htmlFor={sliderId}>Light delay</label>
            <Hint about="Light delay" hint={HINTS.lightDelay} />
            <span className="ml-auto font-medium text-violet-400">{milliseconds} ms</span>
          </div>
          <input id={sliderId} aria-valuetext={`${milliseconds} ms`} ref={slider} type="range" min="0" max={MAXIMUM_LIGHT_DELAY_MILLISECONDS} step="10" value={milliseconds}
            onChange={event => change(Number(event.target.value))} className="w-full" />
        </div>
      )}
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
    </div>
  );
}
