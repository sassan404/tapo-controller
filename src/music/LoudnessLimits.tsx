import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Hint } from '../components/Hint';
import { correctedLoudness, LoudnessRange, MusicChoices, SMALLEST_LOUDNESS_GAP } from './musicChoices';
import { HINTS } from './musicHints';
import { Slider } from './MusicStyleSettings';

/** How far back This is the loudest looks. */
const LOUDEST_MILLISECONDS = 5000;
const NEVER_WHITE = 100;

/** How loud it is now and was at most in the last seconds, from 0 to 100, or null while the app does not listen. */
function useLoudness(): { now: number; loudest: number } | null {
  const [shown, setShown] = useState<{ now: number; loudest: number } | null>(null);
  const recent = useRef<{ at: number; loudness: number }[]>([]);
  useEffect(() => {
    const levelsListening = listen<{ loudness: number }>('sound-levels', ({ payload }) => {
      const at = performance.now();
      recent.current = [...recent.current.filter(heard => at - heard.at < LOUDEST_MILLISECONDS), { at, loudness: payload.loudness }];
      setShown({
        now: Math.round(payload.loudness * 100),
        loudest: Math.round(Math.max(...recent.current.map(heard => heard.loudness)) * 100),
      });
    });
    const stopListening = listen('sound-stopped', () => {
      recent.current = [];
      setShown(null);
    });
    return () => {
      levelsListening.then(stop => stop());
      stopListening.then(stop => stop());
    };
  }, []);
  return shown;
}

/** Shows the loudness between the two limits, on the same scale as their sliders. */
function LimitSliders({ range, onChange }: { range: LoudnessRange; onChange: (range: LoudnessRange) => void }) {
  const heard = useLoudness();
  const dark = Math.round(range.dark_below * 100);
  const white = Math.round(range.white_above * 100);
  const gap = Math.round(SMALLEST_LOUDNESS_GAP * 100);
  // Moving one limit pushes the other along instead of stopping at it
  const setDark = (limit: number) => onChange(correctedLoudness({ dark_below: limit / 100, white_above: Math.max(white, limit + gap) / 100 }));
  const setWhite = (limit: number) => onChange(correctedLoudness({ dark_below: Math.min(dark, limit - gap) / 100, white_above: limit / 100 }));
  const full = (dark + white) / 2;
  const top = white === NEVER_WHITE ? 'rgb(139, 92, 246)' : '#fff';
  const canUseLoudest = heard !== null && heard.loudest >= gap;

  return (
    <div className="space-y-3">
      <div className="space-y-1">
        <div role="meter" aria-label="Loudness now" aria-valuemin={0} aria-valuemax={100} aria-valuenow={heard?.now ?? 0}
          className="relative h-3 rounded-full border border-zinc-700"
          style={{ background: `linear-gradient(to right, #000 ${dark}%, rgb(139, 92, 246) ${full}%, rgb(139, 92, 246) ${Math.max(full, white - gap)}%, ${top} ${white}%)` }}>
          {heard && <span aria-hidden="true" className="absolute -inset-y-1 w-1 -translate-x-1/2 rounded bg-amber-400" style={{ left: `${heard.now}%` }} />}
        </div>
        <p className="text-xs text-zinc-500">
          {heard ? `Now ${heard.now}%, and at most ${heard.loudest}% in the last 5 seconds.` : 'Start the music to see here how loud it is.'}
        </p>
      </div>
      <Slider label="Dark below" hint={HINTS.darkBelow} value={dark} onChange={setDark} />
      <Slider label="White above" hint={HINTS.whiteAbove} value={white} onChange={setWhite}
        format={limit => limit === NEVER_WHITE ? 'Never white' : `${limit}%`} />
      <div className="flex flex-wrap items-center gap-2">
        <button type="button" disabled={!canUseLoudest} onClick={() => heard && setWhite(heard.loudest)}
          className="px-3 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40 disabled:cursor-not-allowed">
          This is the loudest
        </button>
        <span className="min-w-[200px] flex-1 text-xs text-zinc-500">
          Play something loud, then press it. It sets White above to the loudest of the last 5 seconds.
        </span>
      </div>
    </div>
  );
}

/** Makes the lights dark in quiet moments and white in loud ones, with any pattern. */
export function LoudnessLimits({ choices, onChange }: { choices: MusicChoices; onChange: (changed: Partial<MusicChoices>) => void }) {
  const label = 'Dark when quiet, white when loud';
  return (
    <>
      <div className="flex items-center gap-1.5">
        <label className="flex items-center gap-2 text-sm text-zinc-300">
          <input type="checkbox" checked={choices.use_loudness} onChange={event => onChange({ use_loudness: event.target.checked })} />
          {label}
        </label>
        <Hint about={label} hint={HINTS.loudnessLimits} />
      </div>
      {choices.use_loudness && <LimitSliders range={choices.loudness} onChange={loudness => onChange({ loudness })} />}
    </>
  );
}
