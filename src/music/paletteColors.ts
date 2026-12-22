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

export function paletteSwatchStyle(color: SegmentColor) {
  if ('color_temp' in color) {
    return { backgroundColor: `hsl(30, 100%, ${65 + ((color.color_temp - 2500) / 4000) * 33}%)` };
  }
  return { backgroundColor: `hsl(${color.hue}, ${color.saturation}%, ${Math.max(15, color.brightness / 2)}%)` };
}
