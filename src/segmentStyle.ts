import { SegmentColor } from './segmentAnimation';

/** The color of a lit segment at full brightness. */
export function segmentBackground(segment: SegmentColor) {
  return 'color_temp' in segment
    ? `hsl(30, 100%, ${65 + ((segment.color_temp - 2500) / 4000) * 33}%)`
    : `hsl(${segment.hue}, 100%, ${100 - segment.saturation / 2}%)`;
}

/** The style of one segment, or none when it is off. */
export function segmentStyle(segment: SegmentColor, level: number) {
  if (segment.brightness === 0) return undefined;
  const backgroundColor = segmentBackground(segment);
  // Keep dim segments recognisable next to dark ones
  return { backgroundColor, opacity: (0.4 + (segment.brightness / 100) * 0.6) * level };
}
