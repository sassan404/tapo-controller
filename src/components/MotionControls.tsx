import { useEffect, useRef, useState } from 'react';
import { SegmentAnimation } from '../segmentAnimation';
import { MotionChoice } from '../stripChanges';

const MOTION_LABELS = {
  none: 'Still',
  flicker: 'Flicker',
  breathe: 'Breathe',
  circulating: 'Circulating',
  chasing: 'Chasing',
  bloom: 'Bloom',
  stacking: 'Stacking',
};

function SpeedSlider({ speed, onCommit }: { speed: number; onCommit: (speed: number) => void }) {
  const [shownSpeed, setShownSpeed] = useState(speed);
  const slider = useRef<HTMLInputElement>(null);

  useEffect(() => setShownSpeed(speed), [speed]);

  // The browser's change event comes on release or per key press, while React's onChange also fires during a drag
  useEffect(() => {
    const input = slider.current!;
    const commit = () => onCommit(Number(input.value));
    input.addEventListener('change', commit);
    return () => input.removeEventListener('change', commit);
  });

  return (
    <label className="mt-3 block">
      <span className="flex items-center justify-between mb-2 text-sm text-zinc-400">
        Speed <span className="font-medium text-violet-400">{shownSpeed}</span>
      </span>
      <input ref={slider} type="range" min="1" max="10" value={shownSpeed}
        onChange={event => setShownSpeed(Number(event.target.value))} className="w-full" />
    </label>
  );
}

export function MotionControls({ animation, disabled, lastSpeed, onChoose }: {
  /** The running motion, or null without one. */
  animation: SegmentAnimation | null;
  disabled: boolean;
  /** Used when no motion runs. */
  lastSpeed: number;
  onChoose: (choice: MotionChoice) => void;
}) {
  const runningMotion = animation?.motion ?? 'none';
  // The strip can report a speed of 0, which the backend rejects
  const speed = animation ? Math.min(Math.max(animation.speed, 1), 10) : lastSpeed;

  return (
    <div className="mt-3">
      <div role="group" aria-label="Motion" className="flex flex-wrap gap-1">
        {Object.entries(MOTION_LABELS).map(([motion, label]) => {
          const isRunning = !disabled && motion === runningMotion;
          return (
            <button key={motion} type="button" disabled={disabled} aria-pressed={isRunning}
              // Choosing the running one again would restart it, and turn a plain white into a design
              onClick={() => { if (!isRunning) onChoose({ motion, speed }); }}
              className={`px-3 py-1.5 text-xs rounded-lg transition-colors disabled:opacity-50 disabled:cursor-not-allowed ${isRunning ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-400 enabled:hover:bg-zinc-700'}`}>
              {label}
            </button>
          );
        })}
      </div>
      {animation && !disabled && (
        <SpeedSlider speed={speed} onCommit={newSpeed => onChoose({ motion: animation.motion, speed: newSpeed })} />
      )}
    </div>
  );
}
