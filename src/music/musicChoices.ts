import type { SegmentColor } from '../segmentAnimation';
import type { SoundSource } from './SoundMeter';

export const STYLE_LABELS = { pulse: 'Pulse', level: 'Level', flow: 'Flow', spectrum: 'Spectrum' };

export const COLOR_REACTION_LABELS = {
  next_color_on_beat: 'Next color on the beat',
  follow_tone: 'Follow the tone',
  follow_loudness: 'Follow the loudness',
  off: 'Off',
};

export type ColorReaction = keyof typeof COLOR_REACTION_LABELS;
export type BeatsPerColor = 1 | 2 | 4;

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
};

function correctedReaction(reaction: unknown): ColorReaction {
  return typeof reaction === 'string' && Object.prototype.hasOwnProperty.call(COLOR_REACTION_LABELS, reaction)
    ? reaction as ColorReaction
    : 'next_color_on_beat';
}

function correctedBeats(beats: unknown): BeatsPerColor {
  return beats === 1 || beats === 2 || beats === 4 ? beats : 1;
}

function correctedAmount(amount: unknown): number {
  return typeof amount === 'number' && Number.isFinite(amount) ? Math.min(100, Math.max(0, Math.round(amount))) : 70;
}

/** What was chosen last, in the Studio or with a look. */
export function loadChoices(): MusicChoices {
  try {
    const stored = JSON.parse(localStorage.getItem(CHOICES_KEY) ?? '{}');
    const merged = { ...DEFAULT_CHOICES, ...stored };
    return {
      ...merged,
      color_reaction: correctedReaction(merged.color_reaction),
      beats_per_color: correctedBeats(merged.beats_per_color),
      color_amount: correctedAmount(merged.color_amount),
    };
  } catch {
    return DEFAULT_CHOICES;
  }
}

export function rememberChoices(choices: MusicChoices) {
  localStorage.setItem(CHOICES_KEY, JSON.stringify(choices));
}

export function soundSource({ sourceKind, microphoneId }: MusicChoices): SoundSource {
  return sourceKind === 'room' ? { kind: 'room', microphone_id: microphoneId || null } : { kind: 'this_computer' };
}

export function musicSettings({ style, colors, sensitivity, strength, color_reaction, beats_per_color, color_amount }: MusicChoices): MusicSettings {
  return {
    style,
    colors,
    sensitivity: sensitivity / 100,
    strength: strength / 100,
    color_reaction,
    beats_per_color,
    color_amount: color_amount / 100,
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
  };
}
