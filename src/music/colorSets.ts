import type { SegmentColor } from '../segmentAnimation';

/** As color_sets.rs lists them. */
export interface ColorSet {
  key: string;
  name: string;
  colors: SegmentColor[];
}

export const STRIP_COLORS: ColorSet = { key: 'on_the_strip_now', name: 'On the strip now', colors: [] };
export const CUSTOM_COLORS = 'custom';
export const RANDOM_COLORS = 'random';
/** Its colors are known only to the app, once the music plays. */
export const RANDOM_SET: ColorSet = { key: RANDOM_COLORS, name: 'Random', colors: [] };
