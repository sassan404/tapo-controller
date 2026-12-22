import type { SegmentColor } from '../segmentAnimation';
import { correctedPaletteColors, DEFAULT_PALETTE_COLORS } from './paletteColors';

const SHOW_DESIGN_KEY = 'show-design-choices';

/** What the Show tool uses when it designs an automatic show. */
export interface ShowDesignChoices {
  /** `custom`, `random`, or the key of a built-in color set. */
  colors: string;
  custom_colors: SegmentColor[];
  /** Flash white on strong moments, and fade to white at the end. */
  white_flash: boolean;
  /** Move beat colors halfway towards the note's light color. */
  note_tint: boolean;
}

export function defaultShowDesignChoices(): ShowDesignChoices {
  return {
    colors: 'custom',
    custom_colors: DEFAULT_PALETTE_COLORS.map(color => ({ ...color })),
    white_flash: false,
    note_tint: false,
  };
}

export function loadShowDesignChoices(): ShowDesignChoices {
  try {
    const stored = JSON.parse(localStorage.getItem(SHOW_DESIGN_KEY) ?? '{}');
    const fallback = defaultShowDesignChoices();
    if (typeof stored !== 'object' || stored === null || Array.isArray(stored)) return fallback;
    const fields = stored as Record<string, unknown>;
    return {
      colors: typeof fields.colors === 'string' ? fields.colors : fallback.colors,
      custom_colors: correctedPaletteColors(fields.custom_colors),
      white_flash: fields.white_flash === true,
      note_tint: fields.note_tint === true,
    };
  } catch {
    return defaultShowDesignChoices();
  }
}

export function rememberShowDesignChoices(choices: ShowDesignChoices) {
  localStorage.setItem(SHOW_DESIGN_KEY, JSON.stringify(choices));
}
