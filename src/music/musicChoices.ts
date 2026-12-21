import type { SegmentColor } from '../segmentAnimation';
import type { SoundSource } from './SoundMeter';

export const STYLE_LABELS = { pulse: 'Pulse', level: 'Level', flow: 'Flow', spectrum: 'Spectrum' };

export interface MusicChoices {
  sourceKind: SoundSource['kind'];
  /** Empty for the default microphone. */
  microphoneId: string;
  style: keyof typeof STYLE_LABELS;
  colors: string;
  /** 0 to 100. */
  sensitivity: number;
  strength: number;
}

/** As live_music.rs reads them, with sliders from 0 to 1. */
export interface MusicSettings {
  style: MusicChoices['style'];
  colors: string;
  sensitivity: number;
  strength: number;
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
  sourceKind: 'this_computer', microphoneId: '', style: 'pulse', colors: 'disco', sensitivity: 50, strength: 70,
};

/** What was chosen last, in the Studio or with a look. */
export function loadChoices(): MusicChoices {
  try {
    return { ...DEFAULT_CHOICES, ...JSON.parse(localStorage.getItem(CHOICES_KEY) ?? '{}') };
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

export function musicSettings({ style, colors, sensitivity, strength }: MusicChoices): MusicSettings {
  return { style, colors, sensitivity: sensitivity / 100, strength: strength / 100 };
}

/** The choices with this look, which keep what the app listens to. */
export function withLook(choices: MusicChoices, { settings }: MusicLook): MusicChoices {
  return {
    ...choices,
    style: settings.style,
    colors: settings.colors,
    sensitivity: Math.round(settings.sensitivity * 100),
    strength: Math.round(settings.strength * 100),
  };
}
