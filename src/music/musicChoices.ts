import type { SegmentColor } from '../segmentAnimation';
import { correctedTouch, DEFAULT_TOUCH, LightTouch } from './lightTouch';
import { chosenCombination, ColorCombination, correctedCombinations, withColorsOfLook, withSource } from './colorCombinations';
import { CUSTOM_COLORS } from './colorSets';
import { correctedPaletteColors } from './paletteColors';
import type { SoundSource } from './SoundMeter';

export const STYLE_LABELS = {
  pulse: 'Pulse', level: 'Level', flow: 'Flow', spectrum: 'Spectrum',
  wave: 'Wave', ripple: 'Ripple', trail: 'Trail', sparkle: 'Sparkle', drums: 'Drums',
};

export const STYLE_DESCRIPTIONS = {
  pulse: 'A flash on each beat.',
  level: 'Fills from the middle as sound gets louder.',
  flow: 'Colors drift faster with lively music.',
  spectrum: 'Low to high sounds spread along the strip.',
  wave: 'A new color travels on each beat.',
  ripple: 'A beat sends a soft ring along the strip.',
  trail: 'Recent sound travels along the strip.',
  sparkle: 'High hits light random segments.',
  drums: 'Bass, middle and high hits have their own parts.',
};

export const STYLE_GOOD_FOR: Record<MusicStyle, string> = {
  pulse: 'dance and pop',
  wave: 'a steady beat',
  ripple: 'slower songs with a beat',
  level: 'any music',
  spectrum: 'full songs with many sounds',
  trail: 'a voice or one instrument',
  flow: 'calm music',
  drums: 'strong drums',
  sparkle: 'cymbals and hi-hats',
};

/** The styles by what they follow, in the order they are shown. */
export const STYLE_GROUPS: Record<string, MusicStyle[]> = {
  'On the beat': ['pulse', 'wave', 'ripple'],
  'With the sound': ['level', 'spectrum', 'trail', 'flow'],
  'On drum hits': ['drums', 'sparkle'],
};

const COLOR_REACTIONS = [
  'next_color_on_beat', 'follow_tone', 'follow_loudness', 'notes_as_light', 'notes_from_colors', 'follow_mood', 'off',
] as const;

/** What can move the colors. A choice starts with its first reaction, and older looks may have another of them. */
export const COLOR_CHANGES: { label: string; reactions: ColorReaction[] }[] = [
  { label: 'On the beat', reactions: ['next_color_on_beat'] },
  { label: 'With the sound', reactions: ['follow_tone', 'follow_loudness'] },
  { label: 'With the notes', reactions: ['notes_from_colors', 'notes_as_light'] },
  { label: 'With the mood', reactions: ['follow_mood'] },
  { label: 'Stay', reactions: ['off'] },
];

export const BEAT_SOUND_LABELS = { all: 'All', bass: 'Bass', middle: 'Middle', high: 'High' };

/** What ruleWords.ts explains and turns into sentences. */
export const RULE_SOUND_LABELS = {
  beat: 'Beat', bar_start: 'First beat of a bar', bass_hit: 'Bass hit', middle_hit: 'Middle hit', high_hit: 'High hit',
  kick: 'Kick drum', snare: 'Snare drum', hi_hat: 'Hi-hat', drop: 'Drop',
  volume: 'Volume', bass: 'Bass', middle: 'Middle sounds', high: 'High sounds', tone: 'Low or high sound',
  note: 'Note', drums: 'All drums', melody: 'Voice and melody', bands: 'Equalizer, low to high',
  build_up: 'Build-up', quiet_break: 'Break without bass', bass_note: 'Bass note', chord: 'Chord',
  own_hit: 'Hit in a range I choose', own_range: 'A range I choose', held_note: 'Held note', loud_jump: 'Sudden loud moment', energy: 'Energy of the song',
  left: 'Left side of the sound', right: 'Right side of the sound',
};

export const RULE_EFFECT_LABELS = {
  flash: 'Flash', ripple: 'Send a ring', color_wave: 'Send the next color along', sparkle: 'Sparkle', next_color: 'Switch to the next color',
  fill: 'Turn on more lights', glow: 'Get brighter', trail: 'Send light along', drift: 'Get brighter while the colors drift',
  follow_color: 'Move the colors', spectrum: 'Equalizer', patches: 'Moving patches',
};

export const WAVE_START_LABELS = { center: 'Center', ends: 'Both ends', start: 'Start', end: 'End' } as const;

export type MusicStyle = keyof typeof STYLE_LABELS;
export type ColorReaction = typeof COLOR_REACTIONS[number];
export type BeatSounds = keyof typeof BEAT_SOUND_LABELS;
export type BeatsPerColor = 1 | 2 | 4;
export type BeatsPerFlash = 1 | 2 | 4;
export type WaveStart = keyof typeof WAVE_START_LABELS;
export type TrailSounds = 'volume' | 'bass' | 'middle' | 'high';
export type SpectrumBands = 3 | 8 | 16;
export type RuleSound = keyof typeof RULE_SOUND_LABELS;
export type RuleEffect = keyof typeof RULE_EFFECT_LABELS;
export type RuleColor = 'own' | 'white' | { set_color: number };

/** The sounds of a rule in the groups of its list. */
export const RULE_SOUND_GROUPS: Record<string, RuleSound[]> = {
  'Things that happen': ['beat', 'kick', 'snare', 'hi_hat', 'drop', 'loud_jump'],
  'Things that rise and fall': ['volume', 'bass', 'middle', 'high', 'melody', 'held_note', 'own_range', 'drums', 'bands'],
  'More that happen': ['bar_start', 'bass_hit', 'middle_hit', 'high_hit', 'own_hit'],
  'More that rise and fall': ['energy', 'build_up', 'quiet_break', 'tone', 'note', 'bass_note', 'chord', 'left', 'right'],
};

export const NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'] as const;
export const DRUM_LABELS = { kick: 'Kick', snare: 'Snare', hi_hat: 'Hi-hat' } as const;
export type Drum = keyof typeof DRUM_LABELS;

export interface DrumChoice {
  enabled: boolean;
  /** 1.5 to 12, like the hit strength. */
  threshold: number;
}

export interface MusicKey {
  /** C = 0. */
  tonic: number;
  minor: boolean;
}

export type TempoSpeed = 'half' | 'as_found' | 'double';

/** In Hz, 20 to 16000. */
export interface SoundRange {
  lowest: number;
  highest: number;
}

export interface OwnRange extends SoundRange {
  /** 1.5 to 12, like the hit strength. */
  threshold: number;
}

/** As detect_settings.rs reads them. */
export interface DetectSettings {
  kick: DrumChoice;
  snare: DrumChoice;
  hi_hat: DrumChoice;
  /** 50 to 1000 milliseconds. */
  hit_gap_milliseconds: number;
  /** Which notes count, C first. */
  notes: boolean[];
  /** 0.1 to 0.8. */
  note_clarity: number;
  /** Null finds the key. */
  key: MusicKey | null;
  only_key_notes: boolean;
  /** 0 to 1. */
  section_sensitivity: number;
  /** 0 only strong beats to 1 soft ones too, without a beat line. */
  beat_sensitivity: number;
  tempo_speed: TempoSpeed;
  /** The tapped beats per minute, 40 to 220, or null to find them. */
  own_tempo: number | null;
  beats_per_bar: 3 | 4;
  own_range: OwnRange;
  /** 200 to 3000 milliseconds. */
  pause_milliseconds: number;
  dark_in_pauses: boolean;
  /** 0 to 1. */
  jump_sensitivity: number;
}

export const DEFAULT_DETECT: DetectSettings = {
  kick: { enabled: true, threshold: 3 },
  snare: { enabled: true, threshold: 3 },
  hi_hat: { enabled: true, threshold: 3 },
  hit_gap_milliseconds: 150,
  notes: NOTE_NAMES.map(() => true),
  note_clarity: 0.25,
  key: null,
  only_key_notes: false,
  section_sensitivity: 0.5,
  beat_sensitivity: 0.5,
  tempo_speed: 'as_found',
  own_tempo: null,
  beats_per_bar: 4,
  own_range: { lowest: 40, highest: 120, threshold: 3 },
  pause_milliseconds: 400,
  dark_in_pauses: false,
  jump_sensitivity: 0.5,
};

export const LOWEST_TEMPO = 40;
export const HIGHEST_TEMPO = 220;
export const LOWEST_FREQUENCY = 20;
export const HIGHEST_FREQUENCY = 16000;
/** The upper end of a range is at least this many times its lower end. */
export const NARROWEST_RANGE = 1.25;

export const MAXIMUM_LIGHT_RULES = 8;
export const MAXIMUM_RULE_COLORS = 8;

export const RULE_EFFECTS_FOR_SOUND: Record<RuleSound, RuleEffect[]> = {
  beat: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  bass_hit: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  middle_hit: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  high_hit: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  bar_start: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  kick: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  snare: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  hi_hat: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  drop: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  volume: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  bass: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  middle: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  high: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  tone: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  note: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  drums: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  melody: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  build_up: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  quiet_break: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  bass_note: ['follow_color', 'glow', 'fill', 'trail', 'drift', 'patches'],
  chord: ['follow_color', 'glow', 'fill', 'trail', 'drift', 'patches'],
  own_hit: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  loud_jump: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  own_range: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  left: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  right: ['fill', 'glow', 'trail', 'drift', 'follow_color', 'patches'],
  energy: ['glow', 'follow_color', 'fill', 'trail', 'drift', 'patches'],
  bands: ['spectrum'],
  held_note: ['patches', 'glow', 'fill', 'drift'],
};

export interface RuleArea {
  from_percent: number;
  to_percent: number;
  mirrored: boolean;
}

export interface LightRule {
  enabled: boolean;
  sound: RuleSound;
  effect: RuleEffect;
  area: RuleArea;
  color: RuleColor;
  brightness: number;
  every_beats: BeatsPerColor;
  start: WaveStart;
  speed: number;
  tail: number;
  count: number;
  fade_milliseconds: number;
  bands: SpectrumBands;
  amount: number;
  /** 0 sharp to 100 smooth. Null keeps the older rule timing. */
  smoothness: number | null;
  /** An older Pulse shape carried over when switching to rules. */
  flash_shape: FlashShape | null;
  /** Set when switching from a Pulse without any chosen timing, to keep its own fade. */
  automatic_fade: boolean;
  /** Makes a loud hit brighter than a soft one, from darkest to brightness. */
  louder_is_brighter: boolean;
  /** 0 to 1. */
  darkest: number;
  /** The part of the sound for own_range, own_hit and held_note. Null uses the one in Detect, or voices for held_note. */
  range: SoundRange | null;
  /** 1 to 8 seconds until a held note is at full strength. */
  grow_seconds: number;
  /** 1 to 15 lights for each spot of sparkle or patches. */
  size: number;
}

export function defaultLightRule(): LightRule {
  return {
    enabled: true,
    sound: 'beat',
    effect: 'flash',
    area: { from_percent: 0, to_percent: 100, mirrored: false },
    color: 'own',
    brightness: 1,
    every_beats: 1,
    start: 'center',
    speed: 25,
    tail: 12,
    count: 4,
    fade_milliseconds: 300,
    bands: 3,
    amount: 0.7,
    smoothness: 0,
    flash_shape: null,
    automatic_fade: false,
    louder_is_brighter: false,
    darkest: 0.1,
    range: null,
    grow_seconds: 3,
    size: 1,
  };
}

/** Where the lights are dark and where they are white, both from 0 (silence) to 1 (as loud as it gets). */
export interface LoudnessRange {
  dark_below: number;
  /** At 1 they never turn white. */
  white_above: number;
}

export const DEFAULT_LOUDNESS: LoudnessRange = { dark_below: 0.4, white_above: 0.85 };
/** Leaves room for the colors. */
export const SMALLEST_LOUDNESS_GAP = 0.1;

/** Puts the limits in order, as loudness_range.rs does. */
export function correctedLoudness(value: unknown): LoudnessRange {
  const fields = typeof value === 'object' && value !== null ? value as Record<string, unknown> : {};
  const limit = (number: unknown, lowest: number, highest: number, fallback: number) => (
    Math.round(Math.min(highest, Math.max(lowest, typeof number === 'number' && Number.isFinite(number) ? number : fallback)) * 100) / 100
  );
  const dark_below = limit(fields.dark_below, 0, 1 - SMALLEST_LOUDNESS_GAP, DEFAULT_LOUDNESS.dark_below);
  return { dark_below, white_above: limit(fields.white_above, dark_below + SMALLEST_LOUDNESS_GAP, 1, DEFAULT_LOUDNESS.white_above) };
}

export interface BeatLine {
  /** 1.5 to 12, in steps of 0.1. */
  threshold: number;
  /** 400 to 2000 milliseconds. */
  shortest_gap_milliseconds: number;
  sounds: BeatSounds;
}

export interface FlashShape {
  /** 0 to 500 milliseconds. */
  rise_milliseconds: number;
  /** 0 to 500 milliseconds. */
  hold_milliseconds: number;
  /** 100 to 2000 milliseconds. */
  fade_milliseconds: number;
}

export const DEFAULT_BEAT_LINE: BeatLine = {
  threshold: 2.0,
  shortest_gap_milliseconds: 400,
  sounds: 'all',
};

export const DEFAULT_FLASH_SHAPE: FlashShape = {
  rise_milliseconds: 0,
  hold_milliseconds: 100,
  fade_milliseconds: 300,
};

/** What several styles use, but each keeps for itself. */
export type StyleSettings = Pick<MusicChoices, 'beats_per_color' | 'wave_start' | 'wave_speed'>;

export interface MusicChoices {
  sourceKind: SoundSource['kind'];
  /** Empty for the default microphone. */
  microphoneId: string;
  style: MusicStyle;
  /** At least one. The app hears only the colors of the chosen one. */
  combinations: ColorCombination[];
  combination_id: string;
  /** 0 to 100. */
  sensitivity: number;
  strength: number;
  color_reaction: ColorReaction;
  beats_per_color: BeatsPerColor;
  /** 0 to 100. */
  color_amount: number;
  /** Null finds and predicts the beats automatically. */
  beat_line: BeatLine | null;
  /** Null keeps the ordinary pulse fade. */
  flash_shape: FlashShape | null;
  /** 0 sharp to 100 smooth. Null keeps the older timing. */
  smoothness: number | null;
  beats_per_flash: BeatsPerFlash;
  wave_start: WaveStart;
  wave_speed: number;
  ripple_tail: number;
  trail_sounds: TrailSounds;
  sparkle_count: number;
  hit_threshold: number;
  spectrum_bands: SpectrumBands;
  detect: DetectSettings;
  drum_beats: boolean;
  white_flash: boolean;
  note_tint: boolean;
  touch: LightTouch;
  loudness: LoudnessRange;
  /** The limits above are kept while this is off. */
  use_loudness: boolean;
  rules: LightRule[];
  /** Remembered while a style plays, so that My rules can come back later. */
  use_rules: boolean;
  /** What every style had when it was last left. The settings of the chosen one are above. */
  kept_by_style: Record<MusicStyle, StyleSettings>;
}

/** As live_music.rs reads them, with sliders from 0 to 1. */
export interface MusicSettings {
  style: MusicChoices['style'];
  colors: string;
  custom_colors: SegmentColor[];
  sensitivity: number;
  strength: number;
  color_reaction: ColorReaction;
  beats_per_color: number;
  color_amount: number;
  beat_line: BeatLine | null;
  flash_shape: FlashShape | null;
  smoothness: number | null;
  beats_per_flash: number;
  wave_start: WaveStart;
  wave_speed: number;
  ripple_tail: number;
  trail_sounds: TrailSounds;
  sparkle_count: number;
  hit_threshold: number;
  spectrum_bands: SpectrumBands;
  detect: DetectSettings;
  drum_beats: boolean;
  white_flash: boolean;
  note_tint: boolean;
  strict_colors: boolean;
  touch: LightTouch;
  loudness: LoudnessRange | null;
  rules: LightRule[] | null;
}

/** Made by music_looks.rs. It leaves out what the app listens to. */
export interface MusicLook {
  id: string;
  name: string;
  settings: MusicSettings;
  /** Empty for the colors on the strip. */
  colors: SegmentColor[];
  /** The names of the colors, for the search in the Gallery. */
  color_names: string[];
  is_built_in: boolean;
}

const CHOICES_KEY = 'music-choices';
const DEFAULT_CHOICES: MusicChoices = {
  sourceKind: 'this_computer', microphoneId: '', style: 'pulse',
  ...correctedCombinations({}),
  sensitivity: 50, strength: 70,
  color_reaction: 'next_color_on_beat', beats_per_color: 1, color_amount: 70,
  beat_line: null, flash_shape: null, smoothness: 0, beats_per_flash: 1,
  wave_start: 'center', wave_speed: 25, ripple_tail: 12, trail_sounds: 'volume',
  sparkle_count: 4, hit_threshold: 3.0, spectrum_bands: 16, detect: DEFAULT_DETECT,
  drum_beats: false, white_flash: false, note_tint: false, touch: DEFAULT_TOUCH, loudness: DEFAULT_LOUDNESS, use_loudness: false, rules: [], use_rules: false,
  kept_by_style: correctedKept(null, { beats_per_color: 1, wave_start: 'center', wave_speed: 25 }),
};

/** The settings that each style keeps. Older choices had one set for all of them. */
function correctedKept(kept: unknown, current: StyleSettings): Record<MusicStyle, StyleSettings> {
  const byStyle = typeof kept === 'object' && kept !== null ? kept as Record<string, unknown> : {};
  return Object.fromEntries((Object.keys(STYLE_LABELS) as MusicStyle[]).map(style => {
    const stored = byStyle[style];
    const fields = { ...current, ...(typeof stored === 'object' && stored !== null ? stored : {}) } as Record<string, unknown>;
    return [style, {
      beats_per_color: correctedBeats(fields.beats_per_color),
      wave_start: correctedWaveStart(fields.wave_start),
      wave_speed: correctedRange(fields.wave_speed, 10, 45, 25),
    }];
  })) as Record<MusicStyle, StyleSettings>;
}

/** Another style with the settings that it had. */
export function withStyle(choices: MusicChoices, style: MusicStyle): Partial<MusicChoices> {
  if (style === choices.style) return { style };
  const { beats_per_color, wave_start, wave_speed } = choices;
  return {
    style,
    ...choices.kept_by_style[style],
    kept_by_style: { ...choices.kept_by_style, [choices.style]: { beats_per_color, wave_start, wave_speed } },
  };
}

/** What a style is set to, also while another one is chosen. */
export function settingsOfStyle(choices: MusicChoices, style: MusicStyle): MusicChoices {
  return { ...choices, ...withStyle(choices, style) };
}

/** Whether Sharp to Smooth changes the lights. */
export function usesSmoothness({ style, use_rules, color_reaction }: MusicChoices): boolean {
  return !use_rules && (
    style === 'pulse' || style === 'sparkle' || style === 'drums' || (style !== 'wave' && color_reaction === 'next_color_on_beat')
  );
}

const STYLE_FIELDS: Record<MusicStyle, (keyof MusicChoices)[]> = {
  pulse: ['beats_per_flash', 'white_flash'],
  wave: ['wave_start', 'wave_speed', 'beats_per_color'],
  ripple: ['wave_start', 'wave_speed', 'ripple_tail'],
  level: [],
  spectrum: ['spectrum_bands'],
  trail: ['trail_sounds', 'wave_start', 'wave_speed'],
  flow: [],
  drums: [],
  sparkle: ['sparkle_count'],
};

/** Everything that Adjust shows for the chosen style, as it was at first. */
export function styleDefaults(choices: MusicChoices): Partial<MusicChoices> {
  const fields: (keyof MusicChoices)[] = ['strength', ...STYLE_FIELDS[choices.style], ...(usesSmoothness(choices) ? ['smoothness', 'flash_shape'] as const : [])];
  return Object.fromEntries(fields.map(field => [field, DEFAULT_CHOICES[field]]));
}

function correctedReaction(reaction: unknown): ColorReaction {
  return COLOR_REACTIONS.find(known => known === reaction) ?? 'next_color_on_beat';
}

function correctedBeats(beats: unknown): BeatsPerColor {
  return beats === 1 || beats === 2 || beats === 4 ? beats : 1;
}

function correctedBeatsPerFlash(beats: unknown): BeatsPerFlash {
  return beats === 1 || beats === 2 || beats === 4 ? beats : 1;
}

function correctedWaveStart(start: unknown): WaveStart {
  return start === 'center' || start === 'ends' || start === 'start' || start === 'end' ? start : 'center';
}

function correctedTrailSounds(sounds: unknown): TrailSounds {
  return sounds === 'volume' || sounds === 'bass' || sounds === 'middle' || sounds === 'high' ? sounds : 'volume';
}

function correctedSpectrumBands(bands: unknown): SpectrumBands {
  return bands === 3 || bands === 8 || bands === 16 ? bands : 3;
}

function correctedRange(value: unknown, lowest: number, highest: number, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value)
    ? Math.min(highest, Math.max(lowest, Math.round(value)))
    : fallback;
}

function correctedHitThreshold(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value)
    ? Math.round(Math.min(12, Math.max(1.5, value)) * 10) / 10
    : 3.0;
}

function correctedDrum(value: unknown): DrumChoice {
  const fields = typeof value === 'object' && value !== null ? value as Record<string, unknown> : {};
  return { enabled: fields.enabled !== false, threshold: correctedHitThreshold(fields.threshold) };
}

/** Puts the ends in order and keeps them apart. */
export function correctedOwnRange(value: unknown): OwnRange {
  const fields = typeof value === 'object' && value !== null ? value as Record<string, unknown> : {};
  const ends = [
    correctedRange(fields.lowest, LOWEST_FREQUENCY, HIGHEST_FREQUENCY, DEFAULT_DETECT.own_range.lowest),
    correctedRange(fields.highest, LOWEST_FREQUENCY, HIGHEST_FREQUENCY, DEFAULT_DETECT.own_range.highest),
  ];
  const lowest = Math.min(...ends, HIGHEST_FREQUENCY / NARROWEST_RANGE);
  return {
    lowest,
    highest: Math.max(...ends, Math.ceil(lowest * NARROWEST_RANGE)),
    threshold: correctedHitThreshold(fields.threshold),
  };
}

function correctedSoundRange(value: unknown): SoundRange | null {
  if (typeof value !== 'object' || value === null) return null;
  const { lowest, highest } = correctedOwnRange(value);
  return { lowest, highest };
}

/** Keeps the key order that JSON text comparisons expect. Older choices get the defaults. */
export function correctedDetect(value: unknown): DetectSettings {
  const fields = typeof value === 'object' && value !== null ? value as Record<string, unknown> : {};
  const notes = NOTE_NAMES.map((_, note) => !Array.isArray(fields.notes) || fields.notes[note] !== false);
  const key = typeof fields.key === 'object' && fields.key !== null ? fields.key as Record<string, unknown> : null;
  const share = (number: unknown, lowest: number, highest: number, fallback: number) => (
    typeof number === 'number' && Number.isFinite(number) ? Math.round(Math.min(highest, Math.max(lowest, number)) * 100) / 100 : fallback
  );
  return {
    kick: correctedDrum(fields.kick),
    snare: correctedDrum(fields.snare),
    hi_hat: correctedDrum(fields.hi_hat),
    hit_gap_milliseconds: correctedMilliseconds(fields.hit_gap_milliseconds, 50, 1000, DEFAULT_DETECT.hit_gap_milliseconds),
    notes: notes.includes(true) ? notes : [...DEFAULT_DETECT.notes],
    note_clarity: share(fields.note_clarity, 0.1, 0.8, DEFAULT_DETECT.note_clarity),
    key: key ? { tonic: correctedRange(key.tonic, 0, 11, 0), minor: key.minor === true } : null,
    only_key_notes: fields.only_key_notes === true,
    section_sensitivity: share(fields.section_sensitivity, 0, 1, DEFAULT_DETECT.section_sensitivity),
    beat_sensitivity: share(fields.beat_sensitivity, 0, 1, DEFAULT_DETECT.beat_sensitivity),
    tempo_speed: fields.tempo_speed === 'half' || fields.tempo_speed === 'double' ? fields.tempo_speed : 'as_found',
    own_tempo: typeof fields.own_tempo === 'number' && Number.isFinite(fields.own_tempo)
      ? Math.min(HIGHEST_TEMPO, Math.max(LOWEST_TEMPO, Math.round(fields.own_tempo * 10) / 10))
      : null,
    beats_per_bar: fields.beats_per_bar === 3 ? 3 : 4,
    own_range: correctedOwnRange(fields.own_range),
    pause_milliseconds: correctedMilliseconds(fields.pause_milliseconds, 200, 3000, DEFAULT_DETECT.pause_milliseconds),
    dark_in_pauses: fields.dark_in_pauses === true,
    jump_sensitivity: share(fields.jump_sensitivity, 0, 1, DEFAULT_DETECT.jump_sensitivity),
  };
}

function correctedAmount(amount: unknown): number {
  return typeof amount === 'number' && Number.isFinite(amount) ? Math.min(100, Math.max(0, Math.round(amount))) : 70;
}

function correctedMilliseconds(value: unknown, lowest: number, highest: number, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value)
    ? Math.min(highest, Math.max(lowest, Math.round(value)))
    : fallback;
}

function correctedShare(value: unknown, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : fallback;
}

function correctedSmoothness(value: unknown): number | null {
  if (value === null || value === undefined) return null;
  return typeof value === 'number' && Number.isFinite(value)
    ? Math.min(100, Math.max(0, Math.round(value)))
    : null;
}

function correctedRuleColor(color: unknown): RuleColor {
  // The older note_light looks like own, as only the chosen colors show
  if (color === 'own' || color === 'white') return color;
  if (typeof color === 'object' && color !== null && !Array.isArray(color)) {
    const index = (color as Record<string, unknown>).set_color;
    if (typeof index === 'number' && Number.isFinite(index)) {
      return { set_color: Math.min(MAXIMUM_RULE_COLORS - 1, Math.max(0, Math.round(index))) };
    }
  }
  return 'own';
}

/** Keeps the key order that music_rules.rs and JSON text comparisons expect. */
export function correctedLightRule(value: unknown): LightRule {
  const fallback = defaultLightRule();
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return fallback;
  const fields = value as Record<string, unknown>;
  const sound = typeof fields.sound === 'string' && Object.prototype.hasOwnProperty.call(RULE_SOUND_LABELS, fields.sound)
    ? fields.sound as RuleSound
    : fallback.sound;
  const fitting = RULE_EFFECTS_FOR_SOUND[sound];
  const effect = typeof fields.effect === 'string' && fitting.includes(fields.effect as RuleEffect)
    ? fields.effect as RuleEffect
    : fitting[0];
  const rawArea = typeof fields.area === 'object' && fields.area !== null && !Array.isArray(fields.area)
    ? fields.area as Record<string, unknown>
    : {};
  let from = typeof rawArea.from_percent === 'number' && Number.isFinite(rawArea.from_percent)
    ? Math.min(100, Math.max(0, rawArea.from_percent))
    : 0;
  let to = typeof rawArea.to_percent === 'number' && Number.isFinite(rawArea.to_percent)
    ? Math.min(100, Math.max(0, rawArea.to_percent))
    : 100;
  if (from > to) [from, to] = [to, from];
  const every = fields.every_beats === 1 || fields.every_beats === 2 || fields.every_beats === 4 ? fields.every_beats : 1;
  return {
    enabled: fields.enabled !== false,
    sound,
    effect,
    area: { from_percent: from, to_percent: to, mirrored: rawArea.mirrored === true },
    color: correctedRuleColor(fields.color),
    brightness: correctedShare(fields.brightness, fallback.brightness),
    every_beats: every,
    start: correctedWaveStart(fields.start),
    speed: correctedRange(fields.speed, 10, 45, fallback.speed),
    tail: correctedRange(fields.tail, 6, 20, fallback.tail),
    count: correctedRange(fields.count, 1, 6, fallback.count),
    fade_milliseconds: correctedMilliseconds(fields.fade_milliseconds, 100, 2000, fallback.fade_milliseconds),
    bands: correctedSpectrumBands(fields.bands),
    amount: correctedShare(fields.amount, fallback.amount),
    smoothness: correctedSmoothness(fields.smoothness),
    flash_shape: correctedFlashShape(fields.flash_shape),
    automatic_fade: fields.automatic_fade === true,
    louder_is_brighter: fields.louder_is_brighter === true,
    darkest: correctedShare(fields.darkest, fallback.darkest),
    range: correctedSoundRange(fields.range),
    grow_seconds: correctedRange(fields.grow_seconds, 1, 8, fallback.grow_seconds),
    size: correctedRange(fields.size, 1, 15, fallback.size),
  };
}

/** Another effect with spots of a size that suits it, as patches are much larger than sparkles. */
export function withEffect(rule: LightRule, effect: RuleEffect): LightRule {
  const spots = effect === rule.effect ? {}
    : effect === 'patches' ? { count: 3, size: 10 }
      : rule.effect === 'patches' ? { count: defaultLightRule().count, size: defaultLightRule().size } : {};
  return correctedLightRule({ ...rule, effect, ...spots });
}

/** Whether it follows a part of the sound that it can choose. */
export function hasRange({ sound }: LightRule): boolean {
  return sound === 'own_range' || sound === 'own_hit' || sound === 'held_note';
}

/** Each side of the sound fills its half of the strip, from the middle outwards. */
const SIDE_RULES: LightRule[] = [
  { ...defaultLightRule(), sound: 'left', effect: 'fill', area: { from_percent: 0, to_percent: 50, mirrored: false }, start: 'end' },
  { ...defaultLightRule(), sound: 'right', effect: 'fill', area: { from_percent: 50, to_percent: 100, mirrored: false }, start: 'start' },
].map(correctedLightRule);

/** The rules for the sides that no rule lights yet. */
export function missingSideRules(rules: LightRule[]): LightRule[] {
  return SIDE_RULES.filter(side => !rules.some(rule => rule.enabled && rule.sound === side.sound));
}

export function hasSideRules({ rules, use_rules }: MusicChoices): boolean {
  return use_rules && missingSideRules(rules).length === 0;
}

/** Leaves out the added side rules, and keeps the ones that were changed since. */
export function withoutSideRules(rules: LightRule[]): LightRule[] {
  const added = SIDE_RULES.map(side => JSON.stringify(side));
  return rules.filter(rule => !added.includes(JSON.stringify(correctedLightRule(rule))));
}

export function correctedRules(rules: unknown): LightRule[] {
  return Array.isArray(rules) ? rules.slice(0, MAXIMUM_LIGHT_RULES).map(correctedLightRule) : [];
}

/** Keeps the key order that live_music.rs and JSON text comparisons expect. */
export function correctedBeatLine(line: unknown): BeatLine | null {
  if (line === null || line === undefined) return null;
  if (typeof line !== 'object' || Array.isArray(line)) return null;
  const fields = line as Record<string, unknown>;
  const threshold = typeof fields.threshold === 'number' && Number.isFinite(fields.threshold)
    ? Math.round(Math.min(12, Math.max(1.5, fields.threshold)) * 10) / 10
    : DEFAULT_BEAT_LINE.threshold;
  const shortest_gap_milliseconds = correctedMilliseconds(
    fields.shortest_gap_milliseconds, 400, 2000, DEFAULT_BEAT_LINE.shortest_gap_milliseconds,
  );
  const sounds = typeof fields.sounds === 'string' && Object.prototype.hasOwnProperty.call(BEAT_SOUND_LABELS, fields.sounds)
    ? fields.sounds as BeatSounds
    : DEFAULT_BEAT_LINE.sounds;
  return { threshold, shortest_gap_milliseconds, sounds };
}

/** Keeps the key order that live_music.rs and JSON text comparisons expect. */
export function correctedFlashShape(shape: unknown): FlashShape | null {
  if (shape === null || shape === undefined) return null;
  if (typeof shape !== 'object' || Array.isArray(shape)) return null;
  const fields = shape as Record<string, unknown>;
  return {
    rise_milliseconds: correctedMilliseconds(fields.rise_milliseconds, 0, 500, DEFAULT_FLASH_SHAPE.rise_milliseconds),
    hold_milliseconds: correctedMilliseconds(fields.hold_milliseconds, 0, 500, DEFAULT_FLASH_SHAPE.hold_milliseconds),
    fade_milliseconds: correctedMilliseconds(fields.fade_milliseconds, 100, 2000, DEFAULT_FLASH_SHAPE.fade_milliseconds),
  };
}

/** What was chosen last, in the Studio or with a look. */
export function loadChoices(): MusicChoices {
  try {
    const storedText = localStorage.getItem(CHOICES_KEY);
    const stored = JSON.parse(storedText ?? '{}');
    const merged = { ...DEFAULT_CHOICES, ...stored };
    const smoothness = storedText !== null && !Object.prototype.hasOwnProperty.call(stored, 'smoothness')
      ? null
      : correctedSmoothness(merged.smoothness);
    return {
      sourceKind: merged.sourceKind,
      microphoneId: merged.microphoneId,
      style: merged.style,
      ...correctedCombinations(stored),
      sensitivity: merged.sensitivity,
      strength: merged.strength,
      color_reaction: correctedReaction(merged.color_reaction),
      beats_per_color: correctedBeats(merged.beats_per_color),
      color_amount: correctedAmount(merged.color_amount),
      beat_line: correctedBeatLine(merged.beat_line),
      flash_shape: correctedFlashShape(merged.flash_shape),
      smoothness,
      beats_per_flash: correctedBeatsPerFlash(merged.beats_per_flash),
      wave_start: correctedWaveStart(merged.wave_start),
      wave_speed: correctedRange(merged.wave_speed, 10, 45, 25),
      ripple_tail: correctedRange(merged.ripple_tail, 6, 20, 12),
      trail_sounds: correctedTrailSounds(merged.trail_sounds),
      sparkle_count: correctedRange(merged.sparkle_count, 1, 6, 4),
      hit_threshold: correctedHitThreshold(merged.hit_threshold),
      spectrum_bands: merged.spectrum_bands === undefined ? 16 : correctedSpectrumBands(merged.spectrum_bands),
      detect: correctedDetect(merged.detect),
      drum_beats: merged.drum_beats === true,
      white_flash: merged.white_flash === true,
      note_tint: merged.note_tint === true,
      touch: correctedTouch(merged.touch),
      loudness: correctedLoudness(merged.loudness),
      use_loudness: merged.use_loudness === true,
      rules: correctedRules(merged.rules),
      use_rules: merged.use_rules === true,
      kept_by_style: correctedKept(stored.kept_by_style, merged),
    };
  } catch {
    return { ...DEFAULT_CHOICES, rules: [], use_rules: false, beat_line: null, flash_shape: null, smoothness: 0, beats_per_flash: 1 };
  }
}

export function rememberChoices(choices: MusicChoices) {
  localStorage.setItem(CHOICES_KEY, JSON.stringify(choices));
}

export function soundSource({ sourceKind, microphoneId }: MusicChoices): SoundSource {
  return sourceKind === 'room' ? { kind: 'room', microphone_id: microphoneId || null } : { kind: 'this_computer' };
}

export function musicSettings({
  style, combinations, combination_id, sensitivity, strength, color_reaction, beats_per_color, color_amount,
  beat_line, flash_shape, smoothness, beats_per_flash, wave_start, wave_speed, ripple_tail, trail_sounds,
  sparkle_count, hit_threshold, spectrum_bands, detect, drum_beats, white_flash, note_tint, touch, loudness, use_loudness, rules, use_rules,
}: MusicChoices): MusicSettings {
  const chosen = chosenCombination({ combinations, combination_id });
  return {
    style,
    colors: chosen.source,
    custom_colors: correctedPaletteColors(chosen.colors),
    sensitivity: sensitivity / 100,
    strength: strength / 100,
    color_reaction,
    beats_per_color,
    color_amount: color_amount / 100,
    beat_line: correctedBeatLine(beat_line),
    flash_shape: correctedFlashShape(flash_shape),
    smoothness: correctedSmoothness(smoothness),
    beats_per_flash: correctedBeatsPerFlash(beats_per_flash),
    wave_start: correctedWaveStart(wave_start),
    wave_speed: correctedRange(wave_speed, 10, 45, 25),
    ripple_tail: correctedRange(ripple_tail, 6, 20, 12),
    trail_sounds: correctedTrailSounds(trail_sounds),
    sparkle_count: correctedRange(sparkle_count, 1, 6, 4),
    hit_threshold: correctedHitThreshold(hit_threshold),
    spectrum_bands: correctedSpectrumBands(spectrum_bands),
    detect: correctedDetect(detect),
    drum_beats: drum_beats === true,
    white_flash: white_flash === true,
    note_tint: note_tint === true,
    // Older looks could mix in other colors
    strict_colors: true,
    touch: correctedTouch(touch),
    loudness: use_loudness ? correctedLoudness(loudness) : null,
    rules: use_rules ? correctedRules(rules) : null,
  };
}

/** The style label of a look or setting, which is My rules when it has rules. */
export function styleLabel(settings: Pick<MusicSettings, 'style' | 'rules'>): string {
  return settings.rules ? 'My rules' : STYLE_LABELS[settings.style];
}

/** The choices with this look, which keep what the app listens to. */
export function withLook(choices: MusicChoices, { name, settings }: MusicLook): MusicChoices {
  const lookRules = settings.rules === null || settings.rules === undefined ? null : correctedRules(settings.rules);
  const use_rules = lookRules !== null;
  return {
    ...choices,
    ...withStyle(choices, settings.style),
    ...(settings.colors === CUSTOM_COLORS && Array.isArray(settings.custom_colors) && settings.custom_colors.length > 0
      ? withColorsOfLook(choices, name, correctedPaletteColors(settings.custom_colors))
      : withSource(choices, name, settings.colors)),
    sensitivity: Math.round(settings.sensitivity * 100),
    strength: Math.round(settings.strength * 100),
    color_reaction: correctedReaction(settings.color_reaction),
    beats_per_color: correctedBeats(settings.beats_per_color),
    color_amount: correctedAmount(Math.round(settings.color_amount * 100)),
    beat_line: correctedBeatLine(settings.beat_line),
    flash_shape: correctedFlashShape(settings.flash_shape),
    smoothness: correctedSmoothness(settings.smoothness),
    beats_per_flash: correctedBeatsPerFlash(settings.beats_per_flash),
    wave_start: correctedWaveStart(settings.wave_start),
    wave_speed: correctedRange(settings.wave_speed, 10, 45, 25),
    ripple_tail: correctedRange(settings.ripple_tail, 6, 20, 12),
    trail_sounds: correctedTrailSounds(settings.trail_sounds),
    sparkle_count: correctedRange(settings.sparkle_count, 1, 6, 4),
    hit_threshold: correctedHitThreshold(settings.hit_threshold),
    spectrum_bands: correctedSpectrumBands(settings.spectrum_bands),
    detect: correctedDetect(settings.detect),
    drum_beats: settings.drum_beats === true,
    white_flash: settings.white_flash === true,
    note_tint: settings.note_tint === true,
    touch: correctedTouch(settings.touch),
    loudness: settings.loudness ? correctedLoudness(settings.loudness) : choices.loudness,
    use_loudness: Boolean(settings.loudness),
    rules: use_rules ? lookRules : choices.rules,
    use_rules,
  };
}
