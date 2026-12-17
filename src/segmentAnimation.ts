export type SegmentColor =
  | { hue: number; saturation: number; brightness: number }
  | { color_temp: number; brightness: number };

export interface SegmentAnimation {
  motion: string;
  /** 1 (slow) to 10 (fast) */
  speed: number;
  /** Colors that the whole strip takes in turn. Empty for a painted design. */
  carousel_colors: SegmentColor[];
}

/** `level` fades a segment from 0 (dark) to 1 (its full color). */
export interface AnimatedSegment {
  color: SegmentColor;
  level: number;
}

// The strip does not report its timing, so these are estimates of the seconds per round.
// Flicker stays below 3 flashes per second, which is safer for photosensitive people.
const ROUND_SECONDS: Record<string, { slowest: number; fastest: number }> = {
  flicker: { slowest: 3, fastest: 0.6 },
  breathe: { slowest: 6, fastest: 1.5 },
  circulating: { slowest: 10, fastest: 2 },
  chasing: { slowest: 5, fastest: 1.5 },
  bloom: { slowest: 5, fastest: 1.5 },
  stacking: { slowest: 20, fastest: 6 },
};

const STACKED_BLOCKS = 10;

export function canAnimate(animation: SegmentAnimation | null): animation is SegmentAnimation {
  return animation !== null && animation.motion in ROUND_SECONDS;
}

function segmentLevel(motion: string, position: number, segmentCount: number, progress: number): number {
  switch (motion) {
    case 'flicker':
      return progress < 0.5 ? 1 : 0;
    case 'breathe':
      return (1 - Math.cos(2 * Math.PI * progress)) / 2;
    case 'chasing': {
      const tailLength = segmentCount / 5;
      const distanceBehindHead = progress * (segmentCount + tailLength) - position;
      return distanceBehindHead >= 0 && distanceBehindHead < tailLength ? 1 - distanceBehindHead / tailLength : 0;
    }
    case 'bloom':
      return Math.abs(position + 0.5 - segmentCount / 2) <= (progress * segmentCount) / 2 ? 1 : 0;
    case 'stacking': {
      const blockLength = segmentCount / STACKED_BLOCKS;
      const stackedBlocks = Math.floor(progress * STACKED_BLOCKS);
      const stackStart = segmentCount - stackedBlocks * blockLength;
      const blockStart = (progress * STACKED_BLOCKS - stackedBlocks) * (stackStart - blockLength);
      const isInMovingBlock = position >= Math.floor(blockStart) && position < Math.floor(blockStart) + blockLength;
      return position >= stackStart || isInMovingBlock ? 1 : 0;
    }
    default:
      return 1;
  }
}

/** Estimates how the strip looks after `elapsedSeconds`. It is not in step with the real strip. */
export function animateSegments(
  segments: SegmentColor[],
  { motion, speed, carousel_colors: carouselColors }: SegmentAnimation,
  elapsedSeconds: number,
): AnimatedSegment[] {
  const { slowest, fastest } = ROUND_SECONDS[motion];
  const speedFraction = (Math.min(Math.max(speed, 1), 10) - 1) / 9;
  const rounds = elapsedSeconds / (slowest + (fastest - slowest) * speedFraction);
  const progress = rounds % 1;

  if (motion === 'circulating') {
    const shift = Math.floor(progress * segments.length);
    return segments.map((_, position) => ({
      color: segments[(position - shift + segments.length) % segments.length],
      level: 1,
    }));
  }

  const carouselColor = carouselColors[Math.floor(rounds) % carouselColors.length];
  return segments.map((color, position) => ({
    color: carouselColor ?? color,
    level: segmentLevel(motion, position, segments.length, progress),
  }));
}
