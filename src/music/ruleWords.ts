import { frequencyLabel } from './detectGroups';
import type { LightRule, RuleArea, RuleEffect, RuleSound, SoundRange } from './musicChoices';

/** The parts of the strip that a rule can light, and how a sentence calls them. */
export const RULE_PLACES: { label: string; words: string; area: RuleArea }[] = [
  { label: 'Whole strip', words: 'the whole strip', area: { from_percent: 0, to_percent: 100, mirrored: false } },
  { label: 'Center', words: 'the center of the strip', area: { from_percent: 33, to_percent: 67, mirrored: false } },
  { label: 'Both ends', words: 'both ends of the strip', area: { from_percent: 0, to_percent: 20, mirrored: true } },
  { label: 'First half', words: 'the first half of the strip', area: { from_percent: 0, to_percent: 50, mirrored: false } },
  { label: 'Second half', words: 'the second half of the strip', area: { from_percent: 50, to_percent: 100, mirrored: false } },
];

export function isSamePlace(area: RuleArea, other: RuleArea): boolean {
  return area.from_percent === other.from_percent && area.to_percent === other.to_percent && area.mirrored === other.mirrored;
}

function placeWords(area: RuleArea): string {
  const known = RULE_PLACES.find(place => isSamePlace(place.area, area));
  if (known) return known.words;
  if (area.from_percent >= area.to_percent) return 'no part of the strip';
  return `${Math.round(area.from_percent)}% to ${Math.round(area.to_percent)}% of the strip${area.mirrored ? ' and the same part from the other end' : ''}`;
}

/** What a sound is, in a line below its menu. */
export const RULE_SOUND_HELP: Record<RuleSound, string> = {
  beat: 'The steady pulse that you would tap your foot to.',
  bar_start: 'The strongest beat of each group of three or four. It needs a steady tempo.',
  kick: 'The deep thump of the bass drum.',
  snare: 'The sharp crack that often plays on the second and fourth beat.',
  hi_hat: 'The short hiss of the small cymbals.',
  drop: 'The moment when the bass comes back after some seconds without it.',
  loud_jump: 'A sudden jump in volume.',
  bass_hit: 'Any sudden deep sound, such as a bass string or a kick drum.',
  middle_hit: 'Any sudden sound between deep and high, such as a clap, a guitar or a snare.',
  high_hit: 'Any sudden high sound, such as a cymbal or a hi-hat.',
  own_hit: 'Any sudden sound in a part of the sound, from low to high, that you choose below.',
  volume: 'How loud everything is together.',
  bass: 'How loud the deep sounds are.',
  middle: 'How loud the sounds between deep and high are, such as voices and guitars.',
  high: 'How loud the high sounds are, such as cymbals.',
  drums: 'How loud the short, hard sounds are.',
  melody: 'How loud the held notes are, such as singing or strings.',
  bands: 'All sounds at once, side by side from deep to high.',
  own_range: 'How loud a part of the sound is, from low to high, that you choose below.',
  held_note: 'Grows while one note goes on, such as a long sung "aaa", and fades after it. It listens to the center of the sound, where the singer usually is. A long note of an instrument there counts too.',
  left: 'How loud the left side is. It needs stereo sound from this computer.',
  right: 'How loud the right side is. It needs stereo sound from this computer.',
  tone: 'Whether the music sounds deep and dark, or high and bright.',
  note: 'The strongest note. Each of the 12 notes has its own place.',
  bass_note: 'The deepest note. Each note has its own place in your colors.',
  chord: 'The notes that play together. Each chord has its own place in your colors.',
  build_up: 'Grows while the music keeps getting louder or brighter, as before a drop.',
  quiet_break: 'Is there while the bass is gone and the music goes on.',
  energy: 'How lively the last seconds are, compared with the last minutes.',
};

/** What an effect looks like, in a line below its menu. */
export const RULE_EFFECT_HELP: Record<RuleEffect, string> = {
  flash: 'All its lights turn bright at once and fade.',
  ripple: 'A bright ring runs along the strip.',
  color_wave: 'The next of your colors runs along the strip and stays until the one after it.',
  sparkle: 'A few lights at random places turn bright and fade.',
  next_color: 'Every light takes the next of your colors. It only moves colors, so another rule has to make the light.',
  fill: 'Few lights are on when it is low, and all of them when it is high, like a level meter.',
  glow: 'All its lights get brighter and dimmer together.',
  trail: 'The brightness of each moment runs along the strip, so you see the last second or so of the sound.',
  drift: 'All its lights get brighter and dimmer together, while your colors slowly move along.',
  follow_color: 'The sound moves your colors towards the first or the last one. It only moves colors, so another rule has to make the light.',
  spectrum: 'Each place shows one part of the sound, deep at one end and high at the other, as bright as it is loud.',
  patches: 'Soft spots wander slowly along the strip. They grow and get brighter with the sound, and their colors mix where they meet those of another rule.',
};

const EVERY_BEATS = { 1: 'On each beat', 2: 'On every second beat', 4: 'On every fourth beat' } as const;

/** How a sentence starts when the sound is something that happens. */
const MOMENTS: Partial<Record<RuleSound, string>> = {
  bar_start: 'On the first beat of each bar', kick: 'On each kick drum', snare: 'On each snare drum', hi_hat: 'On each hi-hat',
  drop: 'On each drop', loud_jump: 'When the music suddenly gets loud',
  bass_hit: 'On each bass hit', middle_hit: 'On each middle hit', high_hit: 'On each high hit', own_hit: 'On each hit in my range',
};

/** How it starts when the sound rises and falls. */
const LEVELS: Partial<Record<RuleSound, string>> = {
  volume: 'The louder the music', bass: 'The louder the bass', middle: 'The louder the middle sounds', high: 'The louder the high sounds',
  drums: 'The louder the drums', melody: 'The louder the voice and melody', own_range: 'The louder my range',
  left: 'The louder the left side of the sound', right: 'The louder the right side of the sound',
  tone: 'The higher the sound', bass_note: 'The stronger the bass note', chord: 'The clearer the chord',
  build_up: 'The stronger the build-up', quiet_break: 'The clearer the break without bass', energy: 'The livelier the music', held_note: 'The longer a note is held',
};

/** How it starts when the sound only moves from one place to another. */
const CHANGES: Partial<Record<RuleSound, string>> = {
  tone: 'As the sound goes from low to high', note: 'As the notes change', bass_note: 'As the bass notes change', chord: 'As the chords change',
};

function momentEffect({ effect, count }: LightRule, place: string): string {
  switch (effect) {
    case 'ripple': return `send a ring along ${place}`;
    case 'color_wave': return `send the next color along ${place}`;
    case 'sparkle': return `light ${count} random ${count === 1 ? 'spot' : 'spots'} on ${place}`;
    case 'next_color': return `switch to the next color on ${place}`;
    default: return `flash ${place}`;
  }
}

const patchWords = (count: number) => count === 1 ? 'a moving patch' : `${count} moving patches`;

function levelEffect({ effect, count }: LightRule, place: string): string {
  switch (effect) {
    case 'fill': return `the more lights turn on across ${place}`;
    case 'trail': return `the brighter the light that travels along ${place}`;
    case 'drift': return `the brighter ${place}, while its colors drift`;
    case 'follow_color': return `the further the colors move on ${place}`;
    case 'patches': return `the larger and brighter ${patchWords(count)} on ${place}`;
    default: return `the brighter ${place}`;
  }
}

function changeEffect({ effect, count }: LightRule, place: string): string {
  switch (effect) {
    case 'fill': return `turn on more or fewer lights across ${place}`;
    case 'trail': return `send a brighter or dimmer light along ${place}`;
    case 'drift': return `make ${place} brighter or dimmer, while its colors drift`;
    case 'follow_color': return `move through the colors on ${place}`;
    case 'patches': return `make ${patchWords(count)} larger or smaller on ${place}`;
    default: return `make ${place} brighter or dimmer`;
  }
}

/** Whether it only moves colors, so that something else has to light them. */
export function onlyMovesColors({ effect }: LightRule): boolean {
  return effect === 'next_color' || effect === 'follow_color';
}

/** Whether it moves the colors, in which case a later rule in the list goes over it. */
export function movesColors(rule: LightRule): boolean {
  return onlyMovesColors(rule) || rule.effect === 'color_wave' || rule.effect === 'drift';
}

/** Whether its sound has louder and softer hits, and it makes a light that can show them. */
export function hitsHaveStrength(rule: LightRule): boolean {
  const { sound } = rule;
  return !onlyMovesColors(rule) && (sound === 'beat' || (sound in MOMENTS && sound !== 'drop' && sound !== 'loud_jump'));
}

const rangeWords = ({ lowest, highest }: SoundRange) => `${frequencyLabel(lowest)} to ${frequencyLabel(highest)}`;

/** What a rule does, in one sentence. */
export function ruleSentence(rule: LightRule): string {
  const { sound, effect, color, range } = rule;
  const louder = hitsHaveStrength(rule) && rule.louder_is_brighter ? ', brighter when it is louder' : '';
  const place = placeWords(rule.area);
  const inColor = onlyMovesColors(rule) || color === 'own' ? '' : color === 'white' ? ', in white' : `, in color ${color.set_color + 1}`;
  if (sound === 'bands') return `Show an equalizer, low to high sounds, on ${place}${inColor}.`;
  const moment = sound === 'beat' ? EVERY_BEATS[rule.every_beats] : sound === 'own_hit' && range ? `On each hit from ${rangeWords(range)}` : MOMENTS[sound];
  if (moment) return `${moment}, ${momentEffect(rule, place)}${inColor}${louder}.`;
  const change = CHANGES[sound];
  if (change && (effect === 'follow_color' || !LEVELS[sound])) return `${change}, ${changeEffect(rule, place)}${inColor}.`;
  const level = sound === 'own_range' && range ? `The louder the sounds from ${rangeWords(range)}` : LEVELS[sound];
  return `${level}, ${levelEffect(rule, place)}${inColor}.`;
}
