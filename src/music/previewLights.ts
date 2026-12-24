import type { LightRule, MusicChoices, MusicStyle, RuleSound } from './musicChoices';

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
  color: number | 'white';
  /** 0 to 1. */
  level: number;
}

function distanceFrom(start: PreviewSettings['wave_start'], position: number, length = PREVIEW_LIGHTS) {
  const last = length - 1;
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

/** When a sound happens in the made-up song, in beats: every so many, and how many later. Never more than twice a second. */
const RULE_MOMENTS: Partial<Record<RuleSound, [every: number, offset: number]>> = {
  bar_start: [4, 0], kick: [2, 0], snare: [2, 1], hi_hat: [1, 0.5], bass_hit: [2, 0], middle_hit: [2, 1], high_hit: [1, 0.5],
  own_hit: [2, 0], drop: [6, 0], loud_jump: [6, 0],
};

/** How strong a sound is that rises and falls, from 0 to 1. */
function ruleLevel(sound: RuleSound, seconds: number) {
  const wave = (speed: number, shift = 0) => 0.5 + 0.45 * Math.sin(seconds * speed + shift);
  switch (sound) {
    case 'volume': case 'drums': case 'bass': return volumeAt(seconds);
    case 'left': return wave(2.2);
    case 'right': return wave(2.2, Math.PI);
    case 'build_up': return ((seconds % 5) + 5) % 5 / 5;
    case 'quiet_break': return Math.min(1, Math.max(0, 0.5 + 2 * Math.sin(seconds * 1.2)));
    // Notes jump from one place to another
    case 'note': case 'bass_note': case 'chord': return scattered(Math.floor(seconds / BEAT_SECONDS / 2));
    case 'energy': return wave(0.8);
    case 'high': return wave(3.4);
    // Held for three seconds, and then a pause
    case 'held_note': {
      const since = ((seconds % 4.8) + 4.8) % 4.8;
      return since < 3 ? since / 3 : Math.exp(-(since - 3) / 0.5);
    }
    default: return wave(1.8);
  }
}

/** How loud the hits of the made-up song are, one after the other. */
const HIT_LEVELS = [1, 0.3, 0.7, 0.45];

/** How bright soft spots are that wander and grow, much like patches_share in music_styles.rs. */
function patchesAt({ count, size, color }: LightRule, level: number, local: number, length: number, seconds: number) {
  const shift = typeof color === 'object' ? color.set_color : 5;
  const halfWidth = Math.max(3, size) * SCALE * (0.5 + level) / 2;
  const distances = Array.from({ length: count }, (_, spot) => {
    const turn = spot * 2.4 + shift * 1.9;
    const wander = 0.15 * Math.sin(seconds * (0.21 + 0.04 * Math.sin(turn)) + turn) + 0.1 * Math.sin(seconds * 0.37 + turn * 1.7);
    const along = (spot + 0.5) / count + wander + 0.25 * Math.sin(shift * 2.4);
    const place = Math.abs((((along % 2) + 2) % 2) - 1);
    return Math.abs(local - (1 - place) * (length - 1));
  });
  return Math.max(0, level) ** 0.7 * Math.exp(-((Math.min(...distances) / halfWidth) ** 2));
}

const REST_LEVEL = 0.12;
/** The light of a rule that only moves colors, which another rule would make. */
const MOVED_COLORS_LEVEL = 0.75;

/** What one rule does alone, much like render_rules in music_styles.rs draws it. */
export function previewRule(rule: LightRule, colorCount: number, seconds: number): PreviewLight[] {
  const colors = Math.max(1, colorCount);
  const { sound, effect, area } = rule;
  const positions = Array.from({ length: PREVIEW_LIGHTS }, (_, position) => position);
  const inArea = positions.filter(position => {
    const percent = (position + 0.5) * 100 / PREVIEW_LIGHTS;
    return area.from_percent < area.to_percent && percent >= area.from_percent && percent <= area.to_percent;
  });
  const mirrored = area.mirrored ? inArea.map(position => PREVIEW_LIGHTS - 1 - position) : [];
  const length = inArea.length;
  const [every, offset] = sound === 'beat' ? [rule.every_beats, 0] : RULE_MOMENTS[sound] ?? [1, 0];
  const events = latest(seconds - offset * BEAT_SECONDS, every * BEAT_SECONDS, 8);
  const newest = events[0].number;
  const fade = 0.08 + 0.16 * (rule.smoothness ?? 50) / 100;
  const darkest = Math.min(1, rule.darkest / Math.max(0.01, rule.brightness));
  const lightOf = (number: number) => rule.louder_is_brighter
    ? darkest + (1 - darkest) * HIT_LEVELS[((number % HIT_LEVELS.length) + HIT_LEVELS.length) % HIT_LEVELS.length]
    : 1;
  const speed = rule.speed * SCALE;
  const level = ruleLevel(sound, seconds);
  const ownColor = (position: number) => Math.floor((position * colors) / PREVIEW_LIGHTS);

  return positions.map(position => {
    const direct = inArea.indexOf(position);
    const local = direct >= 0 ? direct : mirrored.indexOf(position);
    const own = ownColor(position);
    if (local < 0) return { color: own, level: REST_LEVEL };
    const along = distanceFrom(rule.start, local, length);
    let color = own;
    let share = 0;
    switch (effect) {
      case 'flash': share = lightOf(newest) * Math.exp(-events[0].age / fade); break;
      case 'ripple': share = Math.max(...events.map(({ number, age }) => lightOf(number) * Math.exp(-Math.abs(age * speed - along) / (rule.tail * SCALE)))); break;
      case 'color_wave': {
        const front = events.find(({ age }) => age * speed >= along);
        if (front) {
          color = ((front.number % colors) + colors) % colors;
          share = lightOf(front.number) * Math.exp(-(front.age - along / speed) / (rule.fade_milliseconds / 1000));
        }
        break;
      }
      case 'sparkle':
        share = Math.max(...events.slice(0, 2).map(({ number, age }) => {
          const reach = (rule.size - 1) * SCALE / 2;
          const isLit = Array.from({ length: rule.count }, (_, spark) => Math.floor(scattered(number * 7 + spark) * length))
            .some(center => Math.abs(center - local) <= reach);
          return isLit ? lightOf(number) * Math.exp(-age / (2 * fade)) : 0;
        }));
        break;
      case 'next_color': color = (((own + newest) % colors) + colors) % colors; break;
      case 'follow_color': {
        const place = local / Math.max(1, length - 1);
        color = Math.min(colors - 1, Math.floor((place + (level - place) * rule.amount) * colors));
        break;
      }
      case 'fill': share = level * (rule.start === 'center' || rule.start === 'ends' ? length / 2 : length) - along; break;
      case 'glow': share = level; break;
      case 'patches': share = patchesAt(rule, level, local, length, seconds); break;
      case 'trail': share = ruleLevel(sound, seconds - along / speed); break;
      case 'drift':
        color = ownColor(inArea[(local + length - Math.floor(seconds * 4) % length) % length]);
        share = 0.5 + 0.5 * level;
        break;
      case 'spectrum': {
        const band = Math.floor((local * rule.bands) / length);
        share = 0.5 + 0.5 * Math.sin(seconds * (1.5 + 2 * scattered(band)) + band * 1.7);
        break;
      }
    }
    if (effect === 'next_color' || effect === 'follow_color') return { color, level: MOVED_COLORS_LEVEL };
    const shown = Math.min(1, Math.max(0, share)) * rule.brightness;
    const picked = rule.color === 'own' ? color : rule.color === 'white' ? 'white' : Math.min(colors - 1, rule.color.set_color);
    // Where the rule makes no light, the strip keeps its own dim color
    return { color: shown > 0.05 ? picked : color, level: REST_LEVEL + (1 - REST_LEVEL) * shown };
  });
}

/** What several rules do together, where the brightest shows. */
export function previewRules(rules: LightRule[], colorCount: number, seconds: number): PreviewLight[] {
  const each = rules.map(rule => previewRule(rule, colorCount, seconds));
  return each[0].map((_, position) => each.map(lights => lights[position]).reduce((best, light) => light.level > best.level ? light : best));
}
