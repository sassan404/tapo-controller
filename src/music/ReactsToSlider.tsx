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

/** From 0 (only the strongest sounds) to 100, by the average strength that is needed. */
function positionOf(settings: Settings): number {
  const logs = thresholdsOf(settings).map(Math.log);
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
function movedTo(base: Settings, position: number): Settings {
  const from = positionOf(base);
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
      section_sensitivity: sensitivity(detect.section_sensitivity),
      jump_sensitivity: sensitivity(detect.jump_sensitivity),
    },
  };
}

const textOf = ({ beat_line, hit_threshold, detect }: Settings) => JSON.stringify([beat_line, hit_threshold, detect]);

/** The one slider that most songs need. */
export function ReactsToSlider({ choices, onChange }: { choices: MusicChoices; onChange: (changed: Partial<MusicChoices>) => void }) {
  /** Where the last move began. Moving on from there keeps the differences that an end of the slider would press flat. */
  const move = useRef<{ base: Settings; position: number; result: string } | null>(null);
  const settings: Settings = { beat_line: choices.beat_line, hit_threshold: choices.hit_threshold, detect: choices.detect };
  const lastMove = move.current?.result === textOf(settings) ? move.current : null;
  const usesBeats = isGroupUsed(choices, 'beats');
  const works = (['drums', 'range', 'song'] as const).some(group => isGroupUsed(choices, group)) || (usesBeats && choices.beat_line !== null);

  const change = (position: number) => {
    const base = lastMove?.base ?? settings;
    const moved = movedTo(base, position);
    move.current = { base, position, result: textOf(moved) };
    onChange(moved);
  };

  return (
    <div>
      <div className="flex">
        <Slider label="Reacts to" hint={HINTS.reactsTo} value={lastMove?.position ?? positionOf(settings)} disabled={!works} onChange={change}
          format={position => position < 20 ? 'Only strong sounds' : position < 45 ? 'Fewer sounds' : position <= 55 ? 'Normal' : position <= 80 ? 'More sounds' : 'Soft sounds too'} />
      </div>
      {!works && (
        <p className="mt-1.5 text-xs text-zinc-500">
          {usesBeats ? 'Your lights follow the beats, which the app finds by itself, so there is nothing to set here.'
            : 'Your lights do not wait for beats or hits now, so there is nothing to set here.'}
        </p>
      )}
    </div>
  );
}
