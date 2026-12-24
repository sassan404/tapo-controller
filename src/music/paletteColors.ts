import type { HsvColor } from 'react-colorful';
import type { SegmentColor } from '../segmentAnimation';

export const MAXIMUM_PALETTE_COLORS = 8;

/** The palette new users start with, the same four colors as Vivid. */
export const DEFAULT_PALETTE_COLORS: SegmentColor[] = [
  { hue: 0, saturation: 100, brightness: 100 },
  { hue: 240, saturation: 100, brightness: 100 },
  { hue: 120, saturation: 100, brightness: 100 },
  { hue: 300, saturation: 100, brightness: 100 },
];

function clamped(value: unknown, lowest: number, highest: number, fallback: number) {
  return typeof value === 'number' && Number.isFinite(value)
    ? Math.min(highest, Math.max(lowest, Math.round(value)))
    : fallback;
}

export function correctedPaletteColors(value: unknown): SegmentColor[] {
  if (!Array.isArray(value)) return DEFAULT_PALETTE_COLORS.map(color => ({ ...color }));
  const colors: SegmentColor[] = [];
  for (const color of value.slice(0, MAXIMUM_PALETTE_COLORS)) {
    if (typeof color !== 'object' || color === null || Array.isArray(color)) continue;
    const fields = color as Record<string, unknown>;
    if (typeof fields.color_temp === 'number' && Number.isFinite(fields.color_temp)) {
      colors.push({
        color_temp: clamped(fields.color_temp, 2500, 6500, 4000),
        brightness: clamped(fields.brightness, 0, 100, 100),
      });
    } else if (typeof fields.hue === 'number' && typeof fields.saturation === 'number') {
      colors.push({
        hue: clamped(fields.hue, 0, 360, 0) % 360,
        saturation: clamped(fields.saturation, 0, 100, 100),
        brightness: clamped(fields.brightness, 0, 100, 100),
      });
    }
  }
  return colors.length > 0 ? colors : DEFAULT_PALETTE_COLORS.map(color => ({ ...color }));
}

export function paletteColorToHsv(color: SegmentColor): HsvColor {
  if ('color_temp' in color) {
    return { h: 30, s: 0, v: color.brightness };
  }
  return { h: color.hue, s: color.saturation, v: color.brightness };
}

export function hsvToPaletteColor({ h, s, v }: HsvColor): SegmentColor {
  return {
    hue: Math.round(h) % 360,
    saturation: Math.round(Math.min(100, Math.max(0, s))),
    brightness: Math.round(Math.min(100, Math.max(0, v))),
  };
}

/** The look of a color on the screen. Dark ones stay recognizable, and black is almost black. */
export function paletteSwatchStyle(color: SegmentColor) {
  const light = color.brightness === 0 ? 0.08 : 0.3 + (color.brightness / 100) * 0.7;
  const [hue, saturation] = 'color_temp' in color
    ? [30, 2 * (0.35 - ((color.color_temp - 2500) / 4000) * 0.33)]
    : [color.hue, color.saturation / 100];
  // From hue, saturation and value to what CSS takes
  const lightness = light * (1 - saturation / 2);
  const cssSaturation = lightness === 0 || lightness === 1 ? 0 : (light - lightness) / Math.min(lightness, 1 - lightness);
  return { backgroundColor: `hsl(${hue}, ${Math.round(cssSaturation * 100)}%, ${Math.round(lightness * 100)}%)` };
}

/** The different lit colors in their order, at most 8, as distinct_lit_colors in music_styles.rs finds them. */
export function distinctLitColors(colors: SegmentColor[]): SegmentColor[] {
  const texts = colors.map(color => JSON.stringify(color));
  const distinct = colors.filter((color, index) => color.brightness > 0 && texts.indexOf(texts[index]) === index);
  if (distinct.length <= MAXIMUM_PALETTE_COLORS) return distinct;
  return Array.from({ length: MAXIMUM_PALETTE_COLORS }, (_, number) => (
    distinct[Math.floor((number * (distinct.length - 1)) / (MAXIMUM_PALETTE_COLORS - 1))]
  ));
}

/** The list with the item one place earlier or later. */
export function withMoved<Item>(items: Item[], index: number, direction: -1 | 1): Item[] {
  const target = index + direction;
  if (index < 0 || target < 0 || target >= items.length) return items;
  const moved = [...items];
  [moved[index], moved[target]] = [moved[target], moved[index]];
  return moved;
}
