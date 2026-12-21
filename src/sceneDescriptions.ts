import { SegmentColor } from './segmentAnimation';

export interface NamedColor {
  color: SegmentColor;
  name: string;
}

/** Made by scene_descriptions.rs. */
export interface SceneDescription {
  kind: 'strip' | 'live' | 'evolving';
  /** Whether the colors change by themselves. */
  moves: boolean;
  colors: NamedColor[];
  more_color_count: number;
  /** The names of all colors. */
  color_names: string[];
  motion: string;
  speed: string | null;
}

/** Colors that a live scene can use, from the scene with this key. */
export interface LiveColorOption {
  key: string;
  name: string;
  colors: NamedColor[];
}

/** The words of the interface for the kinds of the code. */
export const LIVE_WORD = 'Ever-changing';
export const EVOLVING_WORD = 'Over time';

/** One word for how the colors change. */
export function changeWord({ kind, moves }: SceneDescription) {
  if (kind === 'live') return LIVE_WORD;
  if (kind === 'evolving') return EVOLVING_WORD;
  return moves ? 'Moving' : 'Still';
}
