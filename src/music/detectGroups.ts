import { DETECT_PRESETS, isChosen, withPreset } from './detectPresets';
import { DEFAULT_DETECT, DetectSettings, Drum, DRUM_LABELS, MusicChoices, NOTE_NAMES, RuleSound } from './musicChoices';

/** The fine-tuning of Detect, in the order it is shown. */
export const DETECT_GROUPS = {
  beats: 'Beats and tempo', drums: 'Drums and hits', range: 'My range', notes: 'Notes and key', song: 'Song parts and loudness',
} as const;
export type DetectGroup = keyof typeof DETECT_GROUPS;

const DETECT_FIELDS: Record<DetectGroup, (keyof DetectSettings)[]> = {
  beats: ['beat_sensitivity', 'tempo_speed', 'own_tempo', 'beats_per_bar'],
  drums: ['kick', 'snare', 'hi_hat', 'hit_gap_milliseconds'],
  range: ['own_range'],
  notes: ['notes', 'note_clarity', 'key', 'only_key_notes'],
  song: ['section_sensitivity', 'jump_sensitivity'],
};

const GROUP_SOUNDS: Record<DetectGroup, RuleSound[]> = {
  beats: ['beat', 'bar_start'],
  drums: ['kick', 'snare', 'hi_hat', 'bass_hit', 'middle_hit', 'high_hit'],
  range: ['own_hit', 'own_range'],
  notes: ['note'],
  song: ['build_up', 'quiet_break', 'drop', 'loud_jump'],
};

/** The settings of one group taken from other choices. */
function groupFrom(choices: MusicChoices, group: DetectGroup, source: Pick<MusicChoices, 'beat_line' | 'drum_beats' | 'hit_threshold' | 'detect'>): Partial<MusicChoices> {
  const fields = Object.fromEntries(DETECT_FIELDS[group].map(field => [field, source.detect[field]]));
  return {
    detect: { ...choices.detect, ...fields },
    ...(group === 'beats' && { beat_line: source.beat_line, drum_beats: source.drum_beats }),
    ...(group === 'drums' && { hit_threshold: source.hit_threshold }),
  };
}

/** One group as it was at first. */
export function groupDefaults(choices: MusicChoices, group: DetectGroup): Partial<MusicChoices> {
  return groupFrom(choices, group, { beat_line: null, drum_beats: false, hit_threshold: 3, detect: DEFAULT_DETECT });
}

/** Whether the user changed a group, which a ready-made setting does not count as. */
export function isGroupChanged(choices: MusicChoices, group: DetectGroup): boolean {
  if (isChosen(choices, groupDefaults(choices, group))) return false;
  // What a ready-made setting leaves alone has to be as it was at first
  const atFirst = { ...choices, detect: DEFAULT_DETECT };
  return !Object.values(DETECT_PRESETS).some(preset => isChosen(choices, groupFrom(choices, group, { ...atFirst, ...withPreset(atFirst, preset) })));
}

/** Whether a group changes the lights with the chosen style or rules. */
export function isGroupUsed(choices: MusicChoices, group: DetectGroup): boolean {
  const { style, color_reaction: reaction, use_rules, note_tint } = choices;
  if (group === 'notes' && note_tint) return true;
  if (use_rules) {
    return choices.rules.some(rule => rule.enabled && GROUP_SOUNDS[group].includes(rule.sound)
      // A rule with a range of its own uses only the strength of this one, for its hits
      && !(rule.sound === 'own_range' && rule.range));
  }
  switch (group) {
    case 'beats': return ['pulse', 'wave', 'ripple'].includes(style) || reaction === 'next_color_on_beat';
    case 'drums': return style === 'sparkle' || style === 'drums';
    case 'notes': return style !== 'wave' && (reaction === 'notes_as_light' || reaction === 'notes_from_colors');
    default: return false;
  }
}

/** Says how to use a group that changes nothing now. */
export const HOW_TO_USE: Record<DetectGroup, string> = {
  beats: 'Pick Pulse, Wave or Ripple, or a rule for Beat or First beat of a bar in My rules.',
  drums: 'Pick Sparkle or Drums, or add a rule for a drum or a hit in My rules.',
  range: 'Add a rule for A range I choose in My rules, and let it use the range As in Detect.',
  notes: 'Let the colors move with the notes, or add a rule for Note in My rules.',
  song: 'Add a rule for Build-up, Break without bass, Drop or Sudden loud moment in My rules.',
};

export const frequencyLabel = (frequency: number) => frequency < 1000 ? `${frequency} Hz` : `${(frequency / 1000).toFixed(1)} kHz`;

/** What a closed group is set to. */
export function groupSummary(choices: MusicChoices, group: DetectGroup): string {
  const { detect } = choices;
  switch (group) {
    case 'beats': {
      const tempo = detect.own_tempo !== null ? `${Math.round(detect.own_tempo)} BPM, tapped`
        : detect.tempo_speed === 'half' ? 'half speed' : detect.tempo_speed === 'double' ? 'double speed' : '';
      return [choices.beat_line ? 'My line' : detect.beat_sensitivity < 0.5 ? 'Strong beats' : detect.beat_sensitivity > 0.5 ? 'Soft beats too' : 'Automatic', choices.drum_beats && 'drums only', tempo, detect.beats_per_bar === 3 && '3 beats in a bar']
        .filter(Boolean).join(', ');
    }
    case 'drums': {
      const drums = (Object.keys(DRUM_LABELS) as Drum[]).filter(drum => detect[drum].enabled).map(drum => DRUM_LABELS[drum]);
      return [...drums, 'hits'].join(', ');
    }
    case 'range': return `${frequencyLabel(detect.own_range.lowest)} to ${frequencyLabel(detect.own_range.highest)}`;
    case 'notes': {
      const count = detect.notes.filter(Boolean).length;
      const key = detect.key ? `${NOTE_NAMES[detect.key.tonic]} ${detect.key.minor ? 'minor' : 'major'}` : 'finds the key';
      return `${count === detect.notes.length ? 'All notes' : `${count} ${count === 1 ? 'note' : 'notes'}`}, ${key}`;
    }
    case 'song': return `Parts ${Math.round(detect.section_sensitivity * 100)}%, loud moments ${Math.round(detect.jump_sensitivity * 100)}%`;
  }
}
