import { DEFAULT_DETECT, DetectSettings, MusicChoices } from './musicChoices';

interface DetectPreset {
  hit_threshold: number;
  drum_beats: boolean;
  /** What it leaves out stays as it is: the notes, the key, the tempo, the bar and the range. */
  detect: Partial<DetectSettings>;
}

const drum = (threshold: number, enabled = true) => ({ enabled, threshold });

/** Ready-made settings for a kind of music. */
export const DETECT_PRESETS: Record<string, DetectPreset> = {
  Dance: {
    hit_threshold: 3, drum_beats: true,
    detect: {
      kick: drum(2.5), snare: drum(3), hi_hat: drum(3), hit_gap_milliseconds: 130, note_clarity: 0.25,
      section_sensitivity: 0.6, pause_milliseconds: 400, jump_sensitivity: 0.5,
    },
  },
  Rock: {
    hit_threshold: 3.5, drum_beats: true,
    detect: {
      kick: drum(3.5), snare: drum(3), hi_hat: drum(4), hit_gap_milliseconds: 150, note_clarity: 0.3,
      section_sensitivity: 0.3, pause_milliseconds: 400, jump_sensitivity: 0.5,
    },
  },
  Calm: {
    hit_threshold: 5, drum_beats: false,
    detect: {
      kick: drum(5), snare: drum(5), hi_hat: drum(6), hit_gap_milliseconds: 400, note_clarity: 0.2,
      section_sensitivity: 0.3, pause_milliseconds: 1000, jump_sensitivity: 0.3,
    },
  },
  'Voice and guitar': {
    hit_threshold: 2.5, drum_beats: false,
    detect: {
      kick: drum(3, false), snare: drum(3, false), hi_hat: drum(3, false), hit_gap_milliseconds: 200, note_clarity: 0.35,
      section_sensitivity: 0.2, pause_milliseconds: 700, jump_sensitivity: 0.6,
    },
  },
};

export function withPreset(choices: MusicChoices, { hit_threshold, drum_beats, detect }: DetectPreset): Partial<MusicChoices> {
  return { hit_threshold, drum_beats, beat_line: null, detect: { ...choices.detect, ...detect } };
}

/** Everything in Detect as it was at first. */
export function detectDefaults(): Partial<MusicChoices> {
  return { hit_threshold: 3, drum_beats: false, beat_line: null, sensitivity: 50, detect: DEFAULT_DETECT };
}

/** Whether these settings are chosen now. */
export function isChosen(choices: MusicChoices, changed: Partial<MusicChoices>): boolean {
  return JSON.stringify({ ...choices, ...changed }) === JSON.stringify(choices);
}
