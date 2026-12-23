import { useState } from 'react';
import { Hint } from '../components/Hint';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { BeatGraph, GRAPH_LABELS, GraphKind } from './BeatGraph';
import { detectDefaults, DETECT_PRESETS, isChosen, withPreset } from './detectPresets';
import { Choice, labelClassName, MusicSection, RowLabel, rowClassName, Slider } from './MusicStyleSettings';
import {
  BEAT_SOUND_LABELS, BeatLine, DEFAULT_BEAT_LINE, defaultLightRule, DetectSettings, Drum, DRUM_LABELS, LightRule,
  MAXIMUM_LIGHT_RULES, MusicChoices, NOTE_NAMES, RuleSound,
} from './musicChoices';
import { HINTS } from './musicHints';
import { OwnRangePicker } from './OwnRangePicker';
import { HeardLight, HeardMoment, ListeningState, useSound } from './SoundMeter';
import { TempoAndBarHelp } from './TempoAndBarHelp';

const DRUMS = Object.keys(DRUM_LABELS) as Drum[];
const HITS: HeardMoment[] = ['bass', 'middle', 'high'];

/** Each side of the sound fills its half of the strip, from the middle outwards. */
const SIDE_RULES: LightRule[] = [
  { ...defaultLightRule(), sound: 'left', effect: 'fill', area: { from_percent: 0, to_percent: 50, mirrored: false }, start: 'end' },
  { ...defaultLightRule(), sound: 'right', effect: 'fill', area: { from_percent: 50, to_percent: 100, mirrored: false }, start: 'start' },
];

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
export function DetectSection({ choices, onChange }: {
  choices: MusicChoices;
  onChange: (changed: Partial<MusicChoices>) => void;
}) {
  const { beat_line: beatLine, style, detect } = choices;
  const setBeatLine = (changed: Partial<BeatLine>) => onChange({ beat_line: { ...(beatLine ?? DEFAULT_BEAT_LINE), ...changed } });
  const setDetect = (changed: Partial<DetectSettings>) => onChange({ detect: { ...detect, ...changed } });
  const usesInRules = (...sounds: RuleSound[]) => choices.use_rules && choices.rules.some(rule => rule.enabled && sounds.includes(rule.sound));
  const usesHits = choices.use_rules || style === 'sparkle' || style === 'drums';
  const ignoresBeats = !choices.use_rules && !['pulse', 'wave', 'ripple'].includes(style) && choices.color_reaction !== 'next_color_on_beat';
  const listensToComputer = choices.sourceKind === 'this_computer';
  const [graph, setGraph] = useState<GraphKind>('beat');
  const [error, setError] = useState('');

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
  const lightsSides = usesInRules('left') && usesInRules('right');
  const hasRoomForSides = choices.rules.length + SIDE_RULES.length <= MAXIMUM_LIGHT_RULES;

  return (
    <MusicSection title="Detect" explanation="What the app looks for in the music. The meter and the graph show what it finds after Start.">
      <div className={rowClassName}>
        <RowLabel id="detect-presets" label="Ready-made" hint={HINTS.detectPresets} />
        <div role="group" aria-labelledby="detect-presets" className="flex flex-1 flex-wrap gap-1">
          {Object.entries(DETECT_PRESETS).map(([label, preset]) => (
            <Choice key={label} label={label} pressed={isChosen(choices, withPreset(choices, preset))} onClick={() => onChange(withPreset(choices, preset))} />
          ))}
          <button type="button" disabled={isChosen(choices, detectDefaults())} onClick={() => onChange(detectDefaults())}
            className="ml-auto px-3 py-1.5 text-xs rounded-lg text-zinc-300 hover:bg-zinc-800 transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
            Reset
          </button>
        </div>
      </div>

      <div className="space-y-1.5">
        <div className="flex items-center gap-1.5 text-sm text-zinc-400">
          <label htmlFor="detect-graph">Graph</label> <Hint about="Graph" hint={HINTS.beatGraph} />
          <select id="detect-graph" value={graph} onChange={event => setGraph(event.target.value as GraphKind)}
            className="ml-1 px-2 py-1 bg-zinc-900 border border-zinc-800 rounded-lg text-xs text-zinc-200">
            {Object.entries(GRAPH_LABELS).map(([kind, label]) => <option key={kind} value={kind}>{label}</option>)}
          </select>
          <span className="ml-auto"><ListeningState /></span>
        </div>
        <BeatGraph kind={graph} threshold={graphThreshold} onThresholdChange={changeGraphThreshold} />
        {graphNote && <p className="text-xs text-zinc-500">{graphNote}</p>}
      </div>

      <div className="space-y-1.5">
        <div className={rowClassName}>
          <RowLabel id="beat-mode" label="Beats" hint={HINTS.beats} />
          <div role="group" aria-labelledby="beat-mode" className="flex flex-wrap gap-1">
            <Choice label="Automatic" pressed={beatLine === null} onClick={() => onChange({ beat_line: null })} />
            <Choice label="My line" pressed={beatLine !== null} onClick={() => setBeatLine({})} />
          </div>
          <span className="flex h-7 items-center"><HeardLight of={['beat']} /></span>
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

      <TempoAndBarHelp detect={detect} onChange={setDetect} onError={setError} />
      {beatLine && <p className="text-xs text-zinc-500">With My line, every sound above the line is a beat, and the tempo helps only the bar.</p>}
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}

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
            <Slider key={drum} label={`${DRUM_LABELS[drum]} strength`} light={<HeardLight of={[drum]} />} value={detect[drum].threshold} lowest={1.5} highest={12} step={0.1}
              format={value => `${value.toFixed(1)}×`} onChange={threshold => setDetect({ [drum]: { ...detect[drum], threshold } })} />
          ))}
        </div>
      )}
      {!usesInRules('kick', 'snare', 'hi_hat') && <p className="text-xs text-zinc-500">Add a rule for Kick, Snare or Hi-hat in My rules to light them.</p>}
      <div className="space-y-1.5">
        <div className="flex flex-wrap gap-4">
          <Slider label="Hit strength" hint={HINTS.hitStrength} light={<HeardLight of={HITS} />} value={choices.hit_threshold} lowest={1.5} highest={12} step={0.1}
            format={value => `${value.toFixed(1)}×`} onChange={hit_threshold => onChange({ hit_threshold })} />
          <Slider label="Shortest time between hits" hint={HINTS.hitGap} value={detect.hit_gap_milliseconds} lowest={50} highest={1000} step={10}
            format={value => `${value} ms`} onChange={hit_gap_milliseconds => setDetect({ hit_gap_milliseconds })} />
        </div>
        {!usesHits && <p className="text-xs text-zinc-500">Hits do not change the lights with this style.</p>}
      </div>

      <OwnRangePicker range={detect.own_range} onChange={own_range => setDetect({ own_range })} />
      {!usesInRules('own_hit', 'own_range') && <p className="text-xs text-zinc-500">Add a rule for My range or My range hit in My rules to light it.</p>}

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
        <Slider label="Build-up and drop sensitivity" hint={HINTS.sections} light={<HeardLight of={['drop']} />} value={Math.round(detect.section_sensitivity * 100)}
          onChange={sensitivity => setDetect({ section_sensitivity: sensitivity / 100 })} />
      </div>
      {!usesInRules('build_up', 'quiet_break', 'drop', 'bar_start') && (
        <p className="text-xs text-zinc-500">Add a rule for Build-up, Break, Drop or Bar start in My rules to light them.</p>
      )}

      <GroupTitle>Loudness</GroupTitle>
      <div className="flex items-center gap-1.5">
        <label className="flex items-center gap-2 text-sm text-zinc-300">
          <input type="checkbox" checked={detect.dark_in_pauses} onChange={event => setDetect({ dark_in_pauses: event.target.checked })} />
          Go dark when the music stops
        </label>
        <Hint about="Go dark when the music stops" hint={HINTS.pauses} />
      </div>
      <div className="flex flex-wrap gap-4">
        <Slider label="Pause after" value={detect.pause_milliseconds} lowest={200} highest={3000} step={100}
          format={value => `${(value / 1000).toFixed(1)} s`} onChange={pause_milliseconds => setDetect({ pause_milliseconds })} />
        <Slider label="Sudden loud sensitivity" hint={HINTS.loudJump} light={<HeardLight of={['loud_jump']} />} value={Math.round(detect.jump_sensitivity * 100)}
          onChange={sensitivity => setDetect({ jump_sensitivity: sensitivity / 100 })} />
      </div>
      {!usesInRules('loud_jump', 'energy') && (
        <p className="text-xs text-zinc-500">Add a rule for Sudden loud moment or Energy in My rules to light them.</p>
      )}
      <div className={rowClassName}>
        <RowLabel id="detect-sides" label="Left and right" hint={HINTS.sides} />
        <div role="group" aria-labelledby="detect-sides" className="flex flex-1 flex-wrap items-center gap-2">
          <button type="button" disabled={lightsSides || !hasRoomForSides}
            onClick={() => onChange({ use_rules: true, rules: [...choices.rules, ...SIDE_RULES] })}
            className="px-3 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 hover:bg-zinc-700 transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
            Light each side
          </button>
          <span className="text-xs text-zinc-500">
            {!listensToComputer ? 'Only for the sound of this computer. A microphone hears both sides the same.'
              : lightsSides ? 'Each side lights its half of the strip. Change it in My rules.'
              : !hasRoomForSides ? 'My rules is full. Remove a rule or two first.'
              : 'Adds two rules to My rules and turns it on.'}
          </span>
        </div>
      </div>
    </MusicSection>
  );
}
