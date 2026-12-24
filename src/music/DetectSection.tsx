import { useState } from 'react';
import { Hint } from '../components/Hint';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { BeatGraph, GRAPH_LABELS, GraphKind } from './BeatGraph';
import { DETECT_GROUPS, DetectGroup, groupDefaults, groupSummary, HOW_TO_USE, isGroupChanged, isGroupUsed } from './detectGroups';
import { detectDefaults, DETECT_PRESETS, isChosen, withPreset } from './detectPresets';
import { FineTuneGroup, useOpenGroup } from './FineTuneGroup';
import { Choice, labelClassName, MusicSection, RowLabel, rowClassName, Slider } from './MusicStyleSettings';
import {
  BEAT_SOUND_LABELS, BeatLine, DEFAULT_BEAT_LINE, DetectSettings, Drum, DRUM_LABELS, MusicChoices, NOTE_NAMES,
} from './musicChoices';
import { HINTS } from './musicHints';
import { OwnRangePicker } from './OwnRangePicker';
import { ReactsToSlider } from './ReactsToSlider';
import { HeardLight, HeardMoment, ListeningState, useSound } from './SoundMeter';
import { TempoAndBarHelp } from './TempoAndBarHelp';

const DRUMS = Object.keys(DRUM_LABELS) as Drum[];
const HITS: HeardMoment[] = ['bass', 'middle', 'high'];
const GROUPS = Object.keys(DETECT_GROUPS) as DetectGroup[];
const DRUM_GRAPHS: GraphKind[] = ['kick', 'snare', 'hi_hat', 'bass', 'middle', 'high'];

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

/** What the app finds in the music. New ways to detect or classify the sound belong in one of its groups. */
export function DetectSection({ choices, onChange }: {
  choices: MusicChoices;
  onChange: (changed: Partial<MusicChoices>) => void;
}) {
  const { beat_line: beatLine, detect } = choices;
  const setBeatLine = (changed: Partial<BeatLine>) => onChange({ beat_line: { ...(beatLine ?? DEFAULT_BEAT_LINE), ...changed } });
  const setDetect = (changed: Partial<DetectSettings>) => onChange({ detect: { ...detect, ...changed } });
  const { openGroup, toggleGroup } = useOpenGroup('detect-open-group', GROUPS);
  const [drumGraph, setDrumGraph] = useState<GraphKind>('kick');
  const [error, setError] = useState('');

  // The graph shows the sound of the open group
  const graph: GraphKind = openGroup === 'drums' ? drumGraph : openGroup === 'range' ? 'own' : 'beat';
  const isDrumGraph = graph === 'kick' || graph === 'snare' || graph === 'hi_hat';
  const graphThreshold = graph === 'beat' ? beatLine?.threshold ?? null
    : isDrumGraph ? detect[graph].threshold
    : graph === 'own' ? detect.own_range.threshold : choices.hit_threshold;
  const changeGraphThreshold = (threshold: number) => {
    if (graph === 'beat') setBeatLine({ threshold });
    else if (isDrumGraph) setDetect({ [graph]: { ...detect[graph], threshold } });
    else if (graph === 'own') setDetect({ own_range: { ...detect.own_range, threshold } });
    else onChange({ hit_threshold: threshold });
  };
  const graphNote = isDrumGraph && !detect[graph].enabled ? `${GRAPH_LABELS[graph]} is off, so nothing counts.`
    : graph === 'bass' || graph === 'middle' || graph === 'high' ? 'Bass, middle and high hits share one line: Hit strength.' : '';

  const groupSettings = (group: DetectGroup) => {
    switch (group) {
      case 'beats':
        return (
          <>
            <div className={rowClassName}>
              <RowLabel id="beat-mode" label="Beats" hint={HINTS.beats} />
              <div role="group" aria-labelledby="beat-mode" className="flex flex-wrap gap-1">
                <Choice label="Automatic" pressed={beatLine === null} onClick={() => onChange({ beat_line: null })} />
                <Choice label="My line" pressed={beatLine !== null} onClick={() => setBeatLine({})} />
              </div>
              <span className="flex h-7 items-center"><HeardLight of={['beat']} /></span>
            </div>

            {!beatLine && (
              <div className="flex">
                <Slider label="Beat sensitivity" hint={HINTS.beatSensitivity} value={Math.round(detect.beat_sensitivity * 100)}
                  onChange={sensitivity => setDetect({ beat_sensitivity: sensitivity / 100 })} />
              </div>
            )}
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

            <TempoAndBarHelp detect={detect} onChange={setDetect} onError={setError} />
            {beatLine && <p className="text-xs text-zinc-500">With My line, every sound above the line is a beat, and the tempo helps only the bar.</p>}
            {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
          </>
        );
      case 'drums':
        return (
          <>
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
                  <Slider key={drum} label={`${DRUM_LABELS[drum]} strength`} light={<HeardLight of={[drum]} />} value={detect[drum].threshold} lowest={1.5} highest={12} step={0.1}
                    format={value => `${value.toFixed(1)}×`} onChange={threshold => setDetect({ [drum]: { ...detect[drum], threshold } })} />
                ))}
              </div>
            )}
            <div className="flex flex-wrap gap-4">
              <Slider label="Hit strength" hint={HINTS.hitStrength} light={<HeardLight of={HITS} />} value={choices.hit_threshold} lowest={1.5} highest={12} step={0.1}
                format={value => `${value.toFixed(1)}×`} onChange={hit_threshold => onChange({ hit_threshold })} />
              <Slider label="Shortest time between hits" hint={HINTS.hitGap} value={detect.hit_gap_milliseconds} lowest={50} highest={1000} step={10}
                format={value => `${value} ms`} onChange={hit_gap_milliseconds => setDetect({ hit_gap_milliseconds })} />
            </div>
          </>
        );
      case 'range':
        return <OwnRangePicker range={detect.own_range} onChange={own_range => setDetect({ own_range })} />;
      case 'notes':
        return (
          <>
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
          </>
        );
      case 'song':
        return (
          <div className="flex flex-wrap gap-4">
            <Slider label="Build-up and drop sensitivity" hint={HINTS.sections} light={<HeardLight of={['drop']} />} value={Math.round(detect.section_sensitivity * 100)}
              onChange={sensitivity => setDetect({ section_sensitivity: sensitivity / 100 })} />
            <Slider label="Sudden loud sensitivity" hint={HINTS.loudJump} light={<HeardLight of={['loud_jump']} />} value={Math.round(detect.jump_sensitivity * 100)}
              onChange={sensitivity => setDetect({ jump_sensitivity: sensitivity / 100 })} />
          </div>
        );
    }
  };

  return (
    <MusicSection title="Detect" explanation="What the app looks for in the music. The meter and the graph show what it finds after Start.">
      <div className={rowClassName}>
        <RowLabel id="detect-presets" label="Music type" hint={HINTS.detectPresets} />
        <div role="group" aria-labelledby="detect-presets" className="flex flex-1 flex-wrap gap-1">
          {Object.entries(DETECT_PRESETS).map(([label, preset]) => (
            <Choice key={label} label={label} pressed={isChosen(choices, withPreset(choices, preset))} onClick={() => onChange(withPreset(choices, preset))} />
          ))}
          <button type="button" disabled={isChosen(choices, detectDefaults(choices))} onClick={() => onChange(detectDefaults(choices))}
            className="ml-auto px-3 py-1.5 text-xs rounded-lg text-zinc-300 hover:bg-zinc-800 transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
            Reset
          </button>
        </div>
      </div>

      <ReactsToSlider choices={choices} onChange={onChange} />
      {choices.sourceKind === 'room' && (
        <div className="flex">
          <Slider label="Microphone sensitivity" hint={HINTS.sensitivity} value={choices.sensitivity} onChange={sensitivity => onChange({ sensitivity })} />
        </div>
      )}

      <div className="space-y-1.5">
        <div className="flex items-center gap-1.5 text-sm text-zinc-400">
          <span>Graph: {GRAPH_LABELS[graph]}</span> <Hint about="Graph" hint={HINTS.beatGraph} />
          <span className="ml-auto"><ListeningState /></span>
        </div>
        {openGroup === 'drums' && (
          <div role="group" aria-label="Sound in the graph" className="flex flex-wrap gap-1">
            {DRUM_GRAPHS.map(kind => <Choice key={kind} label={GRAPH_LABELS[kind]} pressed={graph === kind} onClick={() => setDrumGraph(kind)} />)}
          </div>
        )}
        <BeatGraph kind={graph} threshold={graphThreshold} onThresholdChange={changeGraphThreshold} />
        {graphNote && <p className="text-xs text-zinc-500">{graphNote}</p>}
      </div>

      <div className="space-y-1.5">
        <p className="text-sm text-zinc-400">Fine-tune</p>
        {GROUPS.map(group => (
          <FineTuneGroup key={group} title={DETECT_GROUPS[group]} summary={groupSummary(choices, group)}
            isChanged={isGroupChanged(choices, group)} isUsed={isGroupUsed(choices, group)}
            unusedNote={`This does not change your lights now. ${HOW_TO_USE[group]}`}
            isOpen={openGroup === group} onToggle={() => toggleGroup(group)}
            canReset={!isChosen(choices, groupDefaults(choices, group))} onReset={() => onChange(groupDefaults(choices, group))}>
            {groupSettings(group)}
          </FineTuneGroup>
        ))}
      </div>
    </MusicSection>
  );
}
