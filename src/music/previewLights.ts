import type { MusicChoices, MusicStyle } from './musicChoices';

/** The small strip on a pattern card. */
export const PREVIEW_LIGHTS = 25;
/** The sizes and speeds of the settings are for a strip of 50. */
const SCALE = PREVIEW_LIGHTS / 50;
/** 100 beats per minute, so that no card flashes more than twice a second. */
const BEAT_SECONDS = 0.6;
const WAVE_WIDTH = 24 * SCALE;

export type PreviewSettings = Pick<MusicChoices,
  'strength' | 'smoothness' | 'beats_per_flash' | 'beats_per_color' | 'wave_start' | 'wave_speed' | 'ripple_tail' | 'sparkle_count' | 'spectrum_bands'>;

export interface PreviewLight {
  /** Its place in the list of colors. */
  color: number;
  /** 0 to 1. */
  level: number;
}

function distanceFrom(start: PreviewSettings['wave_start'], position: number) {
  const last = PREVIEW_LIGHTS - 1;
  switch (start) {
    case 'center': return Math.abs(position - last / 2);
    case 'ends': return Math.min(position, last - position);
    case 'start': return position;
    case 'end': return last - position;
  }
}

/** The volume of a made-up song: louder on each beat, and louder and quieter over some seconds. */
function volumeAt(seconds: number) {
  const sinceBeat = ((seconds % BEAT_SECONDS) + BEAT_SECONDS) % BEAT_SECONDS;
  return 0.35 + 0.2 * Math.sin(seconds * 1.1) + 0.4 * Math.exp(-sinceBeat / 0.25);
}

/** A number from 0 to 1 that looks random but is the same every time. */
function scattered(seed: number) {
  const value = Math.sin(seed * 127.1 + 11.7) * 43758.5453;
  return value - Math.floor(value);
}

/** The latest moments that come every so many seconds, as their number and their age. */
function latest(seconds: number, every: number, count: number) {
  const newest = Math.floor(seconds / every);
  return Array.from({ length: count }, (_, back) => ({ number: newest - back, age: seconds - (newest - back) * every }));
}

/** How a pattern looks at a moment of the made-up song, much like music_styles.rs draws it. */
export function previewLights(style: MusicStyle, settings: PreviewSettings, colorCount: number, seconds: number): PreviewLight[] {
  const colors = Math.max(1, colorCount);
  const lowest = 1 - 0.85 * settings.strength / 100;
  const fade = 0.08 + 0.16 * (settings.smoothness ?? 50) / 100;
  const speed = settings.wave_speed * SCALE;
  const tail = settings.ripple_tail * SCALE;
  const ownColor = (position: number) => Math.floor((position * colors) / PREVIEW_LIGHTS);
  const at = (position: number): PreviewLight => {
    const color = ownColor(position);
    const along = distanceFrom(settings.wave_start, position);
    switch (style) {
      case 'pulse':
        return { color, level: Math.exp(-(seconds % (BEAT_SECONDS * settings.beats_per_flash)) / fade) };
      case 'level':
        return { color, level: volumeAt(seconds) * PREVIEW_LIGHTS / 2 - Math.abs(position - (PREVIEW_LIGHTS - 1) / 2) };
      case 'flow':
        return { color: ownColor((position + PREVIEW_LIGHTS - Math.floor(seconds * 4) % PREVIEW_LIGHTS) % PREVIEW_LIGHTS), level: 0.5 + 0.5 * volumeAt(seconds) };
      case 'spectrum': {
        const band = Math.floor((position * settings.spectrum_bands) / PREVIEW_LIGHTS);
        return { color, level: 0.5 + 0.5 * Math.sin(seconds * (1.5 + 2 * scattered(band)) + band * 1.7) };
      }
      case 'wave': {
        const fronts = latest(seconds, BEAT_SECONDS * settings.beats_per_color, 12).filter(({ age }) => age * speed >= along);
        const front = fronts[0];
        if (!front) return { color, level: 0 };
        return { color: ((front.number % colors) + colors) % colors, level: Math.exp(-(front.age * speed - along) / WAVE_WIDTH) };
      }
      case 'ripple': {
        const levels = latest(seconds, 2 * BEAT_SECONDS, 4).map(({ age }) => Math.exp(-Math.abs(age * speed - along) / tail));
        return { color, level: Math.max(...levels) };
      }
      case 'trail':
        return { color, level: volumeAt(seconds - along / speed) };
      case 'sparkle': {
        const levels = latest(seconds, BEAT_SECONDS, 2).map(({ number, age }) => {
          const isLit = Array.from({ length: settings.sparkle_count }, (_, spark) => Math.floor(scattered(number * 7 + spark) * PREVIEW_LIGHTS)).includes(position);
          return isLit ? Math.exp(-age / (2 * fade)) : 0;
        });
        return { color, level: Math.max(...levels) };
      }
      case 'drums': {
        // The bass in the middle, the snare beside it and the hi-hat at the ends, one after the other
        const fromMiddle = Math.abs(position - (PREVIEW_LIGHTS - 1) / 2) / (PREVIEW_LIGHTS / 2);
        const part = fromMiddle < 1 / 3 ? 0 : fromMiddle < 2 / 3 ? 1 : 2;
        const [offset, every] = [[0, 2], [1, 2], [0.5, 1]][part];
        const age = (((seconds / BEAT_SECONDS - offset) % every) + every) % every * BEAT_SECONDS;
        return { color, level: Math.exp(-age / fade) };
      }
    }
  };
  return Array.from({ length: PREVIEW_LIGHTS }, (_, position) => {
    const { color, level } = at(position);
    return { color, level: lowest + (1 - lowest) * Math.min(1, Math.max(0, level)) };
  });
}
