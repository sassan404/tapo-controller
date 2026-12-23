import { Hint } from '../components/Hint';
import { BeatGraph } from './BeatGraph';
import { Choice, labelClassName, MusicSection, RowLabel, rowClassName, Slider } from './MusicStyleSettings';
import {
  BEAT_SOUND_LABELS, BeatLine, DEFAULT_BEAT_LINE, DetectSettings, Drum, DRUM_LABELS, MusicChoices, NOTE_NAMES, RuleSound,
} from './musicChoices';
import { HINTS } from './musicHints';
import { useSound } from './SoundMeter';

const DRUMS = Object.keys(DRUM_LABELS) as Drum[];

/** Chooses which notes count, and shows how strongly each one sounds now. */
function NotePicker({ notes, onChange }: { notes: boolean[]; onChange: (notes: boolean[]) => void }) {
  const { sound } = useSound();
  const chosenCount = notes.filter(Boolean).length;
  return (
    <div role="group" aria-labelledby="detect-notes" className="flex flex-1 flex-wrap items-center gap-1">
      {NOTE_NAMES.map((name, note) => (
        <button key={name} type="button" aria-pressed={notes[note]} disabled={notes[note] && chosenCount === 1}
          onClick={() => onChange(notes.map((isChosen, index) => (index === note ? !isChosen : isChosen)))}
          className={`relative w-9 overflow-hidden rounded-lg py-1.5 text-xs transition-colors disabled:cursor-not-allowed ${notes[note] ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-500 hover:bg-zinc-700'}`}>
          {name}
          <span aria-hidden="true" className={`absolute bottom-0 left-0 h-1 ${sound?.note === note ? 'bg-amber-300' : 'bg-white/50'}`}
            style={{ width: `${Math.round(Math.min(1, sound?.chroma[note] ?? 0) * 100)}%` }} />
        </button>
      ))}
      {chosenCount < notes.length && <Choice label="All" pressed={false} onClick={() => onChange(notes.map(() => true))} />}
    </div>
  );
}

function GroupTitle({ children }: { children: string }) {
  return <h3 className="border-t border-zinc-800 pt-3 text-sm font-medium text-zinc-300">{children}</h3>;
}

/** What the app finds in the music. New ways to detect or classify the sound belong here. */
export function DetectSection({ choices, hearsSound, onChange }: {
  choices: MusicChoices;
  /** Whether the app listens now, with or without lights. */
  hearsSound: boolean;
  onChange: (changed: Partial<MusicChoices>) => void;
}) {
  const { beat_line: beatLine, style, detect } = choices;
  const setBeatLine = (changed: Partial<BeatLine>) => onChange({ beat_line: { ...(beatLine ?? DEFAULT_BEAT_LINE), ...changed } });
  const setDetect = (changed: Partial<DetectSettings>) => onChange({ detect: { ...detect, ...changed } });
  const usesInRules = (...sounds: RuleSound[]) => choices.use_rules && choices.rules.some(rule => rule.enabled && sounds.includes(rule.sound));
  const usesHits = choices.use_rules || style === 'sparkle' || style === 'drums';
  const ignoresBeats = !choices.use_rules && !['pulse', 'wave', 'ripple'].includes(style) && choices.color_reaction !== 'next_color_on_beat';
  const listensToComputer = choices.sourceKind === 'this_computer';

  return (
    <MusicSection title="Detect" explanation="What the app looks for in the music. The meter shows what it finds.">
      {hearsSound
        ? (
          <div className="space-y-1.5">
            <p className="flex items-center gap-1.5 text-sm text-zinc-400">Beat graph <Hint about="Beat graph" hint={HINTS.beatGraph} /></p>
            <BeatGraph beatLine={beatLine} onThresholdChange={threshold => setBeatLine({ threshold })} />
          </div>
        )
        : <p className="text-xs text-zinc-500">The graph of the beats appears when you press Listen or Start.</p>}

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

      <div className="flex flex-wrap gap-4">
        <Slider label="Sensitivity" hint={HINTS.sensitivity} value={choices.sensitivity} disabled={listensToComputer}
          note={listensToComputer ? 'for the microphone' : undefined} onChange={sensitivity => onChange({ sensitivity })} />
      </div>

      <GroupTitle>Drums and hits</GroupTitle>
      <div className={rowClassName}>
        <RowLabel id="detect-drums" label="Drums" hint={HINTS.drumKit} />
        <div role="group" aria-labelledby="detect-drums" className="flex flex-wrap gap-1">
          {DRUMS.map(drum => (
            <Choice key={drum} label={DRUM_LABELS[drum]} pressed={detect[drum].enabled}
              onClick={() => setDetect({ [drum]: { ...detect[drum], enabled: !detect[drum].enabled } })} />
          ))}
        </div>
      </div>
      {DRUMS.some(drum => detect[drum].enabled) && (
        <div className="flex flex-wrap gap-4">
          {DRUMS.filter(drum => detect[drum].enabled).map(drum => (
            <Slider key={drum} label={`${DRUM_LABELS[drum]} strength`} value={detect[drum].threshold} lowest={1.5} highest={12} step={0.1}
              format={value => `${value.toFixed(1)}×`} onChange={threshold => setDetect({ [drum]: { ...detect[drum], threshold } })} />
          ))}
        </div>
      )}
      {!usesInRules('kick', 'snare', 'hi_hat') && <p className="text-xs text-zinc-500">Add a rule for Kick, Snare or Hi-hat in My rules to light them.</p>}
      <div className="space-y-1.5">
        <div className="flex flex-wrap gap-4">
          <Slider label="Hit strength" hint={HINTS.hitStrength} value={choices.hit_threshold} lowest={1.5} highest={12} step={0.1}
            format={value => `${value.toFixed(1)}×`} onChange={hit_threshold => onChange({ hit_threshold })} />
          <Slider label="Shortest time between hits" hint={HINTS.hitGap} value={detect.hit_gap_milliseconds} lowest={50} highest={1000} step={10}
            format={value => `${value} ms`} onChange={hit_gap_milliseconds => setDetect({ hit_gap_milliseconds })} />
        </div>
        {!usesHits && <p className="text-xs text-zinc-500">Hits do not change the lights with this style.</p>}
      </div>

      <GroupTitle>Notes and key</GroupTitle>
      <div className={rowClassName}>
        <RowLabel id="detect-notes" label="Notes" hint={HINTS.notes} />
        <NotePicker notes={detect.notes} onChange={notes => setDetect({ notes })} />
      </div>
      <div className={rowClassName}>
        <label htmlFor="detect-key" className={labelClassName}>Key</label>
        <div className="flex flex-1 flex-wrap items-center gap-x-4 gap-y-2">
          <select id="detect-key" value={detect.key ? `${detect.key.tonic}${detect.key.minor ? 'm' : ''}` : ''}
            onChange={event => {
              const chosen = event.target.value;
              setDetect({ key: chosen ? { tonic: parseInt(chosen, 10), minor: chosen.endsWith('m') } : null });
            }}
            className="px-2 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200">
            <option value="">Find it</option>
            {NOTE_NAMES.map((name, tonic) => <option key={name} value={`${tonic}`}>{name} major</option>)}
            {NOTE_NAMES.map((name, tonic) => <option key={`${name}m`} value={`${tonic}m`}>{name} minor</option>)}
          </select>
          <span className="flex items-center gap-1.5">
            <label className="flex items-center gap-2 text-sm text-zinc-300">
              <input type="checkbox" checked={detect.only_key_notes} onChange={event => setDetect({ only_key_notes: event.target.checked })} />
              Ignore notes outside the key
            </label>
            <Hint about="Key" hint={HINTS.key} />
          </span>
        </div>
      </div>
      <div className="flex flex-wrap gap-4">
        <Slider label="Note clarity" hint={HINTS.noteClarity} value={Math.round(detect.note_clarity * 100)} lowest={10} highest={80} step={5}
          onChange={clarity => setDetect({ note_clarity: clarity / 100 })} />
      </div>

      <GroupTitle>Parts of a song</GroupTitle>
      <div className="flex flex-wrap gap-4">
        <Slider label="Build-up and drop sensitivity" hint={HINTS.sections} value={Math.round(detect.section_sensitivity * 100)}
          onChange={sensitivity => setDetect({ section_sensitivity: sensitivity / 100 })} />
      </div>
      {!usesInRules('build_up', 'quiet_break', 'drop', 'bar_start') && (
        <p className="text-xs text-zinc-500">Add a rule for Build-up, Break, Drop or Bar start in My rules to light them.</p>
      )}
    </MusicSection>
  );
}
