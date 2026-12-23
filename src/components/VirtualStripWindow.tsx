import { CSSProperties, useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '../invoke';
import { canAnimate } from '../segmentAnimation';
import { segmentBackground } from '../segmentStyle';
import type { SegmentView } from '../stripReading';
import { useAnimatedSegments } from './LiveStrip';

const SPEED_SECONDS = 3;

/** How bright a screen has to be for the same light, as a strip dims evenly and a screen does not. */
function screenLevel(share: number) {
  return Math.pow(Math.max(0, share), 1 / 2.2);
}

/** What the virtual strip was really sent, and how many changes per second it took lately. */
function useVirtualStrip() {
  const [view, setView] = useState<SegmentView | null>(null);
  const [error, setError] = useState('');
  const [changesPerSecond, setChangesPerSecond] = useState(0);

  useEffect(() => {
    let stopped = false;
    let changeTimes: number[] = [];
    let hasNewerView = false;
    const listening = listen<SegmentView>('virtual-strip-changed', event => {
      hasNewerView = true;
      changeTimes.push(performance.now());
      setView(event.payload);
    });
    // Only then, so that no change is missed in between
    listening
      .then(() => invoke<SegmentView | null>('virtual_strip_view'))
      .then(current => { if (!stopped && !hasNewerView) setView(current); })
      .catch(readError => { if (!stopped) setError(String(readError)); });
    const counter = setInterval(() => {
      const earliest = performance.now() - SPEED_SECONDS * 1000;
      changeTimes = changeTimes.filter(time => time >= earliest);
      setChangesPerSecond(changeTimes.length / SPEED_SECONDS);
    }, 500);
    return () => {
      stopped = true;
      clearInterval(counter);
      listening.then(stopListening => stopListening());
    };
  }, []);

  return { view, error, changesPerSecond };
}

/** The page of the virtual strip's own window: a large strip that glows. */
export function VirtualStripWindow() {
  const { view, error, changesPerSecond } = useVirtualStrip();
  const animation = view?.animation ?? null;
  const segments = useAnimatedSegments(view?.segments ?? [], animation);
  const isOff = view?.source === 'off';

  const lights = segments.map(({ color, level }): CSSProperties | undefined => (
    color.brightness === 0 ? undefined : { backgroundColor: segmentBackground(color), opacity: screenLevel(color.brightness / 100 * level) }
  ));
  const status = !view ? 'Waiting for the virtual strip…' : [
    isOff ? 'Off' : `${view.brightness}%`,
    changesPerSecond > 0 && `${changesPerSecond.toFixed(1)} changes per second`,
    !isOff && canAnimate(animation) && 'Estimated motion',
    !isOff && view.animated && !canAnimate(animation) && 'Moves on a real strip, which is not shown here',
  ].filter(Boolean).join(' · ');

  return (
    <main className="flex h-screen flex-col bg-black p-6">
      <div role="img" aria-label="The lights of the virtual strip" className="relative flex-1 min-h-0">
        {/* The light around the strip */}
        <div className="absolute inset-0 flex blur-2xl">
          {lights.map((style, index) => <span key={index} className="flex-1" style={style} />)}
        </div>
        <div className="absolute inset-x-0 top-1/2 flex h-10 -translate-y-1/2 gap-0.5 rounded-lg bg-zinc-950 p-1 ring-1 ring-zinc-800">
          {lights.map((style, index) => (
            <span key={index} className="flex-1 overflow-hidden rounded-sm bg-zinc-900"><span className="block h-full" style={style} /></span>
          ))}
        </div>
      </div>
      {error
        ? <p role="alert" className="mt-3 text-center text-xs text-red-400">{error}</p>
        : <p className="mt-3 truncate text-center text-xs text-zinc-500">{status}</p>}
    </main>
  );
}
