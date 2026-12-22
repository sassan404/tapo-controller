import type { SegmentColor } from '../segmentAnimation';
import { correctedTouch, DEFAULT_TOUCH, LightTouch } from '../music/lightTouch';
import { correctedPaletteColors, DEFAULT_PALETTE_COLORS } from '../music/paletteColors';

export const MODES = {
  hold: { label: 'Hold', description: 'A color stays until you play or pick another.' },
  blink: { label: 'Blink', description: 'The light goes off and comes back with the next color.' },
  blend: { label: 'Blend', description: 'Each color turns into the next.' },
};
export const LAYOUTS = { one_color: 'One color', side_by_side: 'Side by side' };
export const SLOWEST = 6;
export const FASTEST = 150;

/** As play_source.rs reads it. */
export interface PlayChoices {
  colors: SegmentColor[];
  mode: keyof typeof MODES;
  layout: keyof typeof LAYOUTS;
  changes_per_minute: number;
  /** 0 sharp to 100 smooth. */
  smoothness: number;
  touch: LightTouch;
}

const CHOICES_KEY = 'play-choices';

function limited(value: unknown, lowest: number, highest: number, fallback: number) {
  return typeof value === 'number' && Number.isFinite(value) ? Math.min(highest, Math.max(lowest, Math.round(value))) : fallback;
}

export function loadPlayChoices(): PlayChoices {
  let stored: Record<string, unknown> = {};
  try {
    const parsed = JSON.parse(localStorage.getItem(CHOICES_KEY) ?? '{}');
    if (typeof parsed === 'object' && parsed !== null) stored = parsed;
  } catch { /* The defaults follow */ }
  return {
    colors: correctedPaletteColors(stored.colors ?? DEFAULT_PALETTE_COLORS),
    mode: stored.mode === 'hold' || stored.mode === 'blink' ? stored.mode : 'blend',
    layout: stored.layout === 'side_by_side' ? 'side_by_side' : 'one_color',
    changes_per_minute: limited(stored.changes_per_minute, SLOWEST, FASTEST, 40),
    smoothness: limited(stored.smoothness, 0, 100, 60),
    touch: correctedTouch(stored.touch ?? { ...DEFAULT_TOUCH, echo: 30 }),
  };
}

export function rememberPlayChoices(choices: PlayChoices) {
  localStorage.setItem(CHOICES_KEY, JSON.stringify(choices));
}

/** The speed of these taps, or null while there are too few. Songs that are too fast count half. */
export function speedOfTaps(tapMilliseconds: number[]) {
  if (tapMilliseconds.length < 2) return null;
  const gap = (tapMilliseconds[tapMilliseconds.length - 1] - tapMilliseconds[0]) / (tapMilliseconds.length - 1);
  let speed = 60000 / Math.max(1, gap);
  while (speed > FASTEST) speed /= 2;
  return Math.max(SLOWEST, Math.round(speed));
}
