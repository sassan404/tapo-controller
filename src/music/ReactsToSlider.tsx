import { useRef } from 'react';
import { isGroupUsed } from './detectGroups';
import { Slider } from './MusicStyleSettings';
import { MusicChoices } from './musicChoices';
import { HINTS } from './musicHints';

const LOWEST_THRESHOLD = 1.5;
const HIGHEST_THRESHOLD = 12;
/** In the middle of the slider. */
const USUAL_THRESHOLD = 3;

type Settings = Pick<MusicChoices, 'beat_line' | 'hit_threshold' | 'detect'>;

function thresholdsOf({ hit_threshold, detect }: Settings): number[] {
  return [hit_threshold, detect.kick.threshold, detect.snare.threshold, detect.hi_hat.threshold, detect.own_range.threshold];
}

/** From 0 (only the strongest sounds) to 100: the sensitivity for beats alone, or the average strength that is needed. */
function positionOf(settings: Settings, onlyBeats: boolean): number {
  if (onlyBeats && !settings.beat_line) return Math.round(settings.detect.beat_sensitivity * 100);
  const thresholds = onlyBeats && settings.beat_line ? [settings.beat_line.threshold] : thresholdsOf(settings);
  const logs = thresholds.map(Math.log);
  const average = logs.reduce((sum, log) => sum + log, 0) / logs.length - Math.log(USUAL_THRESHOLD);
  const end = average > 0 ? HIGHEST_THRESHOLD : LOWEST_THRESHOLD;
  return Math.round(50 + (average > 0 ? -50 : 50) * average / Math.log(end / USUAL_THRESHOLD));
}

function averageAt(position: number): number {
  return position < 50
    ? USUAL_THRESHOLD * Math.pow(HIGHEST_THRESHOLD / USUAL_THRESHOLD, (50 - position) / 50)
    : USUAL_THRESHOLD * Math.pow(LOWEST_THRESHOLD / USUAL_THRESHOLD, (position - 50) / 50);
}

/** All strengths and sensitivities moved together, which keeps the differences between them. */
function movedTo(base: Settings, onlyBeats: boolean, position: number): Settings {
  const from = positionOf(base, onlyBeats);
  const times = averageAt(position) / averageAt(from);
  const strength = (threshold: number) => Math.round(Math.min(HIGHEST_THRESHOLD, Math.max(LOWEST_THRESHOLD, threshold * times)) * 10) / 10;
  const sensitivity = (share: number) => Math.round(Math.min(1, Math.max(0, share + (position - from) / 100)) * 100) / 100;
  const { detect, beat_line } = base;
  return {
    beat_line: beat_line && { ...beat_line, threshold: strength(beat_line.threshold) },
    hit_threshold: strength(base.hit_threshold),
    detect: {
      ...detect,
      kick: { ...detect.kick, threshold: strength(detect.kick.threshold) },
      snare: { ...detect.snare, threshold: strength(detect.snare.threshold) },
      hi_hat: { ...detect.hi_hat, threshold: strength(detect.hi_hat.threshold) },
      own_range: { ...detect.own_range, threshold: strength(detect.own_range.threshold) },
      beat_sensitivity: sensitivity(detect.beat_sensitivity),
      section_sensitivity: sensitivity(detect.section_sensitivity),
      jump_sensitivity: sensitivity(detect.jump_sensitivity),
    },
  };
}

const textOf = ({ beat_line, hit_threshold, detect }: Settings, onlyBeats: boolean) => JSON.stringify([beat_line, hit_threshold, detect, onlyBeats]);

/** The one slider that most songs need. It shows only while the lights use something that it moves. */
export function ReactsToSlider({ choices, onChange }: { choices: MusicChoices; onChange: (changed: Partial<MusicChoices>) => void }) {
  /** Where the last move began. Moving on from there keeps the differences that an end of the slider would press flat. */
  const move = useRef<{ base: Settings; position: number; result: string } | null>(null);
  const settings: Settings = { beat_line: choices.beat_line, hit_threshold: choices.hit_threshold, detect: choices.detect };
  const usesSounds = (['drums', 'range', 'song'] as const).some(group => isGroupUsed(choices, group));
  const onlyBeats = !usesSounds;
  if (onlyBeats && !isGroupUsed(choices, 'beats')) return null;
  const lastMove = move.current?.result === textOf(settings, onlyBeats) ? move.current : null;

  const change = (position: number) => {
    const base = lastMove?.base ?? settings;
    const moved = movedTo(base, onlyBeats, position);
    move.current = { base, position, result: textOf(moved, onlyBeats) };
    onChange(moved);
  };

  return (
    <div className="flex">
      <Slider label="Reacts to" hint={HINTS.reactsTo} value={lastMove?.position ?? positionOf(settings, onlyBeats)} onChange={change}
        format={position => position < 20 ? 'Only strong sounds' : position < 45 ? 'Fewer sounds' : position <= 55 ? 'Normal' : position <= 80 ? 'More sounds' : 'Soft sounds too'} />
    </div>
  );
}
