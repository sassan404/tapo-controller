import { Hint } from '../components/Hint';
import { BeatGraph } from './BeatGraph';
import { Choice, MusicSection, RowLabel, rowClassName, Slider } from './MusicStyleSettings';
import { BEAT_SOUND_LABELS, BeatLine, DEFAULT_BEAT_LINE, MusicChoices } from './musicChoices';
import { HINTS } from './musicHints';

/** What the app finds in the music. New ways to detect or classify the sound belong here. */
export function DetectSection({ choices, musicPlays, onChange }: {
  choices: MusicChoices;
  musicPlays: boolean;
  onChange: (changed: Partial<MusicChoices>) => void;
}) {
  const { beat_line: beatLine, style } = choices;
  const setBeatLine = (changed: Partial<BeatLine>) => onChange({ beat_line: { ...(beatLine ?? DEFAULT_BEAT_LINE), ...changed } });
  const usesHits = choices.use_rules || style === 'sparkle' || style === 'drums';
  const ignoresBeats = !choices.use_rules && !['pulse', 'wave', 'ripple'].includes(style) && choices.color_reaction !== 'next_color_on_beat';
  const listensToComputer = choices.sourceKind === 'this_computer';

  return (
    <MusicSection title="Detect" explanation="What counts as a beat or a hit in the music.">
      {musicPlays
        ? (
          <div className="space-y-1.5">
            <p className="flex items-center gap-1.5 text-sm text-zinc-400">Beat graph <Hint about="Beat graph" hint={HINTS.beatGraph} /></p>
            <BeatGraph beatLine={beatLine} onThresholdChange={threshold => setBeatLine({ threshold })} />
          </div>
        )
        : <p className="text-xs text-zinc-500">The graph of the beats appears when the music plays.</p>}

      <div className="space-y-1.5">
        <div className={rowClassName}>
          <RowLabel id="beat-mode" label="Beats" hint={HINTS.beats} />
          <div role="group" aria-labelledby="beat-mode" className="flex flex-wrap gap-1">
            <Choice label="Automatic" pressed={beatLine === null} onClick={() => onChange({ beat_line: null })} />
            <Choice label="My line" pressed={beatLine !== null} onClick={() => setBeatLine({})} />
          </div>
        </div>
        {ignoresBeats && <p className="text-xs text-zinc-500">Beats do not change the lights with this style and color change.</p>}
      </div>

      {beatLine && (
        <>
          <div className={rowClassName}>
            <RowLabel id="beat-listen" label="Listen for" hint={HINTS.beatSounds} />
            <div role="group" aria-labelledby="beat-listen" className="flex flex-wrap gap-1">
              {(Object.keys(BEAT_SOUND_LABELS) as BeatLine['sounds'][]).map(sounds => (
                <Choice key={sounds} label={BEAT_SOUND_LABELS[sounds]} pressed={beatLine.sounds === sounds} onClick={() => setBeatLine({ sounds })} />
              ))}
            </div>
          </div>
          <div className="flex flex-wrap gap-4">
            <Slider label="Shortest gap" hint={HINTS.shortestGap} value={beatLine.shortest_gap_milliseconds} lowest={400} highest={2000} step={50}
              format={value => `${value} ms`} onChange={shortest_gap_milliseconds => setBeatLine({ shortest_gap_milliseconds })} />
          </div>
        </>
      )}

      <div className="flex items-center gap-1.5">
        <label className="flex items-center gap-2 text-sm text-zinc-300">
          <input type="checkbox" checked={choices.drum_beats} onChange={event => onChange({ drum_beats: event.target.checked })} />
          Find beats in the drums only
        </label>
        <Hint about="Find beats in the drums only" hint={HINTS.drumBeats} />
      </div>

      <div className="space-y-1.5">
        <div className="flex flex-wrap gap-4">
          <Slider label="Hit strength" hint={HINTS.hitStrength} value={choices.hit_threshold} lowest={1.5} highest={12} step={0.1}
            format={value => `${value.toFixed(1)}×`} onChange={hit_threshold => onChange({ hit_threshold })} />
          <Slider label="Sensitivity" hint={HINTS.sensitivity} value={choices.sensitivity} disabled={listensToComputer}
            note={listensToComputer ? 'for the microphone' : undefined} onChange={sensitivity => onChange({ sensitivity })} />
        </div>
        {!usesHits && <p className="text-xs text-zinc-500">Hit strength does not change the lights with this style.</p>}
      </div>
    </MusicSection>
  );
}
