import type { SegmentColor } from '../segmentAnimation';
import { correctedTouch, DEFAULT_TOUCH, LightTouch } from './lightTouch';
import { correctedPaletteColors, DEFAULT_PALETTE_COLORS } from './paletteColors';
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

export const COLOR_REACTION_LABELS = {
  next_color_on_beat: 'Next color on the beat',
  follow_tone: 'Follow the tone',
  follow_loudness: 'Follow the loudness',
  notes_as_light: 'Notes as light',
  notes_from_colors: 'Notes from my colours',
  follow_mood: 'Follow mood',
  off: 'Off',
};

export const BEAT_SOUND_LABELS = { all: 'All', bass: 'Bass', middle: 'Middle', high: 'High' };

export const RULE_SOUND_LABELS = {
  beat: 'Beat', bass_hit: 'Bass hit', middle_hit: 'Middle hit', high_hit: 'High hit',
  volume: 'Volume', bass: 'Bass', middle: 'Middle', high: 'High', tone: 'Tone',
  note: 'Note', drums: 'Drums', melody: 'Melody', bands: 'Bands',
};

export const RULE_EFFECT_LABELS = {
  flash: 'Flash', ripple: 'Ripple', color_wave: 'Color wave', sparkle: 'Sparkle', next_color: 'Next color',
  fill: 'Fill', glow: 'Glow', trail: 'Trail', drift: 'Drift', follow_color: 'Follow color', spectrum: 'Spectrum',
};

export type ColorReaction = keyof typeof COLOR_REACTION_LABELS;
export type BeatSounds = keyof typeof BEAT_SOUND_LABELS;
export type BeatsPerColor = 1 | 2 | 4;
export type BeatsPerFlash = 1 | 2 | 4;
export type WaveStart = 'center' | 'ends' | 'start' | 'end';
export type TrailSounds = 'volume' | 'bass' | 'middle' | 'high';
export type SpectrumBands = 3 | 8 | 16;
export type RuleSound = keyof typeof RULE_SOUND_LABELS;
export type RuleEffect = keyof typeof RULE_EFFECT_LABELS;
export type RuleColor = 'own' | 'white' | 'note_light' | { set_color: number };

export const MAXIMUM_LIGHT_RULES = 8;
export const MAXIMUM_RULE_COLORS = 8;

export const RULE_EFFECTS_FOR_SOUND: Record<RuleSound, RuleEffect[]> = {
  beat: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  bass_hit: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  middle_hit: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  high_hit: ['flash', 'ripple', 'color_wave', 'sparkle', 'next_color'],
  volume: ['fill', 'glow', 'trail', 'drift', 'follow_color'],
  bass: ['fill', 'glow', 'trail', 'drift', 'follow_color'],
  middle: ['fill', 'glow', 'trail', 'drift', 'follow_color'],
  high: ['fill', 'glow', 'trail', 'drift', 'follow_color'],
  tone: ['fill', 'glow', 'trail', 'drift', 'follow_color'],
  note: ['fill', 'glow', 'trail', 'drift', 'follow_color'],
  drums: ['fill', 'glow', 'trail', 'drift', 'follow_color'],
  melody: ['fill', 'glow', 'trail', 'drift', 'follow_color'],
  bands: ['spectrum'],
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
  };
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

export interface MusicChoices {
  sourceKind: SoundSource['kind'];
  /** Empty for the default microphone. */
  microphoneId: string;
  style: keyof typeof STYLE_LABELS;
  colors: string;
  custom_colors: SegmentColor[];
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
  drum_beats: boolean;
  white_flash: boolean;
  note_tint: boolean;
  /** Keep the colors to the selected palette: only placement and brightness change. */
  strict_colors: boolean;
  touch: LightTouch;
  rules: LightRule[];
  /** Remembered while a style plays, so that My rules can come back later. */
  use_rules: boolean;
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
  drum_beats: boolean;
  white_flash: boolean;
  note_tint: boolean;
  strict_colors: boolean;
  touch: LightTouch;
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
  sourceKind: 'this_computer', microphoneId: '', style: 'pulse', colors: 'custom',
  custom_colors: DEFAULT_PALETTE_COLORS.map(color => ({ ...color })),
  sensitivity: 50, strength: 70,
  color_reaction: 'next_color_on_beat', beats_per_color: 1, color_amount: 70,
  beat_line: null, flash_shape: null, smoothness: 0, beats_per_flash: 1,
  wave_start: 'center', wave_speed: 25, ripple_tail: 12, trail_sounds: 'volume',
  sparkle_count: 4, hit_threshold: 3.0, spectrum_bands: 16,
  drum_beats: false, white_flash: false, note_tint: false, strict_colors: true, touch: DEFAULT_TOUCH, rules: [], use_rules: false,
};

function correctedReaction(reaction: unknown): ColorReaction {
  return typeof reaction === 'string' && Object.prototype.hasOwnProperty.call(COLOR_REACTION_LABELS, reaction)
    ? reaction as ColorReaction
    : 'next_color_on_beat';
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
  if (color === 'own' || color === 'white' || color === 'note_light') return color;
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
  };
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
      colors: merged.colors,
      custom_colors: correctedPaletteColors(merged.custom_colors),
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
      drum_beats: merged.drum_beats === true,
      white_flash: merged.white_flash === true,
      note_tint: merged.note_tint === true,
      strict_colors: merged.strict_colors !== false,
      touch: correctedTouch(merged.touch),
      rules: correctedRules(merged.rules),
      use_rules: merged.use_rules === true,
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
  style, colors, custom_colors, sensitivity, strength, color_reaction, beats_per_color, color_amount,
  beat_line, flash_shape, smoothness, beats_per_flash, wave_start, wave_speed, ripple_tail, trail_sounds,
  sparkle_count, hit_threshold, spectrum_bands, drum_beats, white_flash, note_tint, strict_colors, touch, rules, use_rules,
}: MusicChoices): MusicSettings {
  return {
    style,
    colors,
    custom_colors: correctedPaletteColors(custom_colors),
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
    drum_beats: drum_beats === true,
    white_flash: white_flash === true,
    note_tint: note_tint === true,
    strict_colors: strict_colors !== false,
    touch: correctedTouch(touch),
    rules: use_rules ? correctedRules(rules) : null,
  };
}

/** The style label of a look or setting, which is My rules when it has rules. */
export function styleLabel(settings: Pick<MusicSettings, 'style' | 'rules'>): string {
  return settings.rules ? 'My rules' : STYLE_LABELS[settings.style];
}

/** The choices with this look, which keep what the app listens to. */
export function withLook(choices: MusicChoices, { settings }: MusicLook): MusicChoices {
  const lookRules = settings.rules === null || settings.rules === undefined ? null : correctedRules(settings.rules);
  const use_rules = lookRules !== null;
  return {
    ...choices,
    style: settings.style,
    colors: settings.colors,
    custom_colors: Array.isArray(settings.custom_colors) && settings.custom_colors.length > 0
      ? correctedPaletteColors(settings.custom_colors)
      : choices.custom_colors,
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
    drum_beats: settings.drum_beats === true,
    white_flash: settings.white_flash === true,
    note_tint: settings.note_tint === true,
    strict_colors: settings.strict_colors === true,
    touch: correctedTouch(settings.touch),
    rules: use_rules ? lookRules : choices.rules,
    use_rules,
  };
}
