import { useEffect, useState } from 'react';
import { AnimatedSegment, animateSegments, canAnimate, SegmentAnimation, SegmentColor } from '../segmentAnimation';
import { segmentStyle } from '../segmentStyle';

const FRAME_MILLISECONDS = 50;

/** Moves the colors as the strip might. They stand still without a known motion. */
export function useAnimatedSegments(segments: SegmentColor[], animation: SegmentAnimation | null): AnimatedSegment[] {
  const [elapsedSeconds, setElapsedSeconds] = useState(0);
  const motion = canAnimate(animation) ? animation.motion : null;

  useEffect(() => {
    if (!motion) return;
    const startedAt = performance.now();
    const frames = setInterval(() => {
      if (!document.hidden) setElapsedSeconds((performance.now() - startedAt) / 1000);
    }, FRAME_MILLISECONDS);
    return () => clearInterval(frames);
  }, [motion]);

  return canAnimate(animation)
    ? animateSegments(segments, animation, elapsedSeconds)
    : segments.map(color => ({ color, level: 1 }));
}

/** The segments side by side, only to look at. Empty until the strip has been read. */
export function LiveStrip({ segments, animation, className }: {
  segments: SegmentColor[];
  animation: SegmentAnimation | null;
  className: string;
}) {
  return (
    <span aria-hidden="true" className={`flex rounded overflow-hidden bg-zinc-800 ${className}`}
      title={canAnimate(animation) ? 'Estimated motion, not in step with the strip' : undefined}>
      {useAnimatedSegments(segments, animation).map(({ color, level }, index) => (
        <span key={index} className="flex-1" style={segmentStyle(color, level)} />
      ))}
    </span>
  );
}
