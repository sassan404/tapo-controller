import type { SegmentColor } from '../segmentAnimation';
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
  off: 'Off',
};

export const BEAT_SOUND_LABELS = { all: 'All', bass: 'Bass', middle: 'Middle', high: 'High' };

export type ColorReaction = keyof typeof COLOR_REACTION_LABELS;
export type BeatSounds = keyof typeof BEAT_SOUND_LABELS;
export type BeatsPerColor = 1 | 2 | 4;
export type BeatsPerFlash = 1 | 2 | 4;
export type WaveStart = 'center' | 'ends' | 'start' | 'end';
export type TrailSounds = 'volume' | 'bass' | 'middle' | 'high';
export type SpectrumBands = 3 | 8 | 16;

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
  beats_per_flash: BeatsPerFlash;
  wave_start: WaveStart;
  wave_speed: number;
  ripple_tail: number;
  trail_sounds: TrailSounds;
  sparkle_count: number;
  hit_threshold: number;
  spectrum_bands: SpectrumBands;
}

/** As live_music.rs reads them, with sliders from 0 to 1. */
export interface MusicSettings {
  style: MusicChoices['style'];
  colors: string;
  sensitivity: number;
  strength: number;
  color_reaction: ColorReaction;
  beats_per_color: number;
  color_amount: number;
  beat_line: BeatLine | null;
  flash_shape: FlashShape | null;
  beats_per_flash: number;
  wave_start: WaveStart;
  wave_speed: number;
  ripple_tail: number;
  trail_sounds: TrailSounds;
  sparkle_count: number;
  hit_threshold: number;
  spectrum_bands: SpectrumBands;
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
  sourceKind: 'this_computer', microphoneId: '', style: 'pulse', colors: 'vivid', sensitivity: 50, strength: 70,
  color_reaction: 'next_color_on_beat', beats_per_color: 1, color_amount: 70,
  beat_line: null, flash_shape: null, beats_per_flash: 1,
  wave_start: 'center', wave_speed: 25, ripple_tail: 12, trail_sounds: 'volume',
  sparkle_count: 4, hit_threshold: 3.0, spectrum_bands: 16,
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
    const stored = JSON.parse(localStorage.getItem(CHOICES_KEY) ?? '{}');
    const merged = { ...DEFAULT_CHOICES, ...stored };
    return {
      sourceKind: merged.sourceKind,
      microphoneId: merged.microphoneId,
      style: merged.style,
      colors: merged.colors,
      sensitivity: merged.sensitivity,
      strength: merged.strength,
      color_reaction: correctedReaction(merged.color_reaction),
      beats_per_color: correctedBeats(merged.beats_per_color),
      color_amount: correctedAmount(merged.color_amount),
      beat_line: correctedBeatLine(merged.beat_line),
      flash_shape: correctedFlashShape(merged.flash_shape),
      beats_per_flash: correctedBeatsPerFlash(merged.beats_per_flash),
      wave_start: correctedWaveStart(merged.wave_start),
      wave_speed: correctedRange(merged.wave_speed, 10, 45, 25),
      ripple_tail: correctedRange(merged.ripple_tail, 6, 20, 12),
      trail_sounds: correctedTrailSounds(merged.trail_sounds),
      sparkle_count: correctedRange(merged.sparkle_count, 1, 6, 4),
      hit_threshold: correctedHitThreshold(merged.hit_threshold),
      spectrum_bands: merged.spectrum_bands === undefined ? 16 : correctedSpectrumBands(merged.spectrum_bands),
    };
  } catch {
    return { ...DEFAULT_CHOICES, beat_line: null, flash_shape: null, beats_per_flash: 1 };
  }
}

export function rememberChoices(choices: MusicChoices) {
  localStorage.setItem(CHOICES_KEY, JSON.stringify(choices));
}

export function soundSource({ sourceKind, microphoneId }: MusicChoices): SoundSource {
  return sourceKind === 'room' ? { kind: 'room', microphone_id: microphoneId || null } : { kind: 'this_computer' };
}

export function musicSettings({
  style, colors, sensitivity, strength, color_reaction, beats_per_color, color_amount,
  beat_line, flash_shape, beats_per_flash, wave_start, wave_speed, ripple_tail, trail_sounds,
  sparkle_count, hit_threshold, spectrum_bands,
}: MusicChoices): MusicSettings {
  return {
    style,
    colors,
    sensitivity: sensitivity / 100,
    strength: strength / 100,
    color_reaction,
    beats_per_color,
    color_amount: color_amount / 100,
    beat_line: correctedBeatLine(beat_line),
    flash_shape: correctedFlashShape(flash_shape),
    beats_per_flash: correctedBeatsPerFlash(beats_per_flash),
    wave_start: correctedWaveStart(wave_start),
    wave_speed: correctedRange(wave_speed, 10, 45, 25),
    ripple_tail: correctedRange(ripple_tail, 6, 20, 12),
    trail_sounds: correctedTrailSounds(trail_sounds),
    sparkle_count: correctedRange(sparkle_count, 1, 6, 4),
    hit_threshold: correctedHitThreshold(hit_threshold),
    spectrum_bands: correctedSpectrumBands(spectrum_bands),
  };
}

/** The choices with this look, which keep what the app listens to. */
export function withLook(choices: MusicChoices, { settings }: MusicLook): MusicChoices {
  return {
    ...choices,
    style: settings.style,
    colors: settings.colors,
    sensitivity: Math.round(settings.sensitivity * 100),
    strength: Math.round(settings.strength * 100),
    color_reaction: correctedReaction(settings.color_reaction),
    beats_per_color: correctedBeats(settings.beats_per_color),
    color_amount: correctedAmount(Math.round(settings.color_amount * 100)),
    beat_line: correctedBeatLine(settings.beat_line),
    flash_shape: correctedFlashShape(settings.flash_shape),
    beats_per_flash: correctedBeatsPerFlash(settings.beats_per_flash),
    wave_start: correctedWaveStart(settings.wave_start),
    wave_speed: correctedRange(settings.wave_speed, 10, 45, 25),
    ripple_tail: correctedRange(settings.ripple_tail, 6, 20, 12),
    trail_sounds: correctedTrailSounds(settings.trail_sounds),
    sparkle_count: correctedRange(settings.sparkle_count, 1, 6, 4),
    hit_threshold: correctedHitThreshold(settings.hit_threshold),
    spectrum_bands: correctedSpectrumBands(settings.spectrum_bands),
  };
}
