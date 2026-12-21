import { useState } from 'react';
import { invoke } from '../invoke';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { Moment, PART_PRESETS, ShowColor, StripPart } from './showTypes';

interface MidiTrack {
  number: number;
  name: string;
  note_count: number;
  lowest_key: number;
  highest_key: number;
}

const smallButton = 'px-2.5 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50';
const NOT_USED = -1;

/** Adds the notes of a MIDI file, track by track, to the edited show. */
export function MidiImport({ colors, onAdd }: { colors: ShowColor[]; onAdd: (moments: Moment[]) => void }) {
  const [tracks, setTracks] = useState<MidiTrack[] | null>(null);
  /** The index into PART_PRESETS for each track, by track number. */
  const [parts, setParts] = useState<Record<number, number>>({});
  const [shiftSeconds, setShiftSeconds] = useState(0);
  const [error, setError] = useState('');
  const [added, setAdded] = useState('');

  const openMidi = async () => {
    setError('');
    setAdded('');
    try {
      const opened = await invoke<MidiTrack[] | null>('open_midi');
      if (!opened) return;
      setTracks(opened);
      // The busiest tracks first, each on a fifth of its own
      setParts(Object.fromEntries(opened.map((track, index) => [track.number, index < 5 ? 3 + index : NOT_USED])));
    } catch (openError) {
      setError(String(openError));
    }
  };

  const addNotes = async () => {
    if (!tracks) return;
    setError('');
    const assignments: { track: number; part: StripPart; color: ShowColor }[] = tracks
      .filter(track => (parts[track.number] ?? NOT_USED) !== NOT_USED)
      .map((track, index) => ({
        track: track.number,
        part: PART_PRESETS[parts[track.number]].part,
        color: colors[index % Math.max(colors.length, 1)] ?? [0, 100, 100, 0],
      }));
    try {
      const moments = await invoke<Moment[]>('midi_moments', { assignments, shiftSeconds });
      onAdd(moments);
      setAdded(`Added ${moments.length} moments. Undo takes them back.`);
    } catch (addError) {
      setError(String(addError));
    }
  };

  return (
    <details className="rounded-lg bg-zinc-900 p-3">
      <summary className="text-sm text-zinc-400 cursor-pointer">Add notes from a MIDI file</summary>
      <div className="mt-3 space-y-3">
        <p className="text-xs text-zinc-500">Each track lights its part of the strip, with higher notes further along it.</p>
        <button type="button" onClick={openMidi} className={smallButton}>Open a MIDI file</button>
        {tracks && (
          <>
            <ul className="space-y-1">
              {tracks.map(track => (
                <li key={track.number} className="flex flex-wrap items-center justify-between gap-2 text-xs">
                  <span className="min-w-0 break-words">{track.name} <span className="text-zinc-500">({track.note_count} notes)</span></span>
                  <label>
                    <span className="sr-only">Part of the strip for {track.name}</span>
                    <select value={parts[track.number] ?? NOT_USED} onChange={event => setParts({ ...parts, [track.number]: Number(event.target.value) })}
                      className="px-2 py-1 bg-zinc-950 border border-zinc-800 rounded-lg text-xs text-zinc-200">
                      <option value={NOT_USED}>Not used</option>
                      {PART_PRESETS.map((preset, index) => <option key={preset.label} value={index}>{preset.label}</option>)}
                    </select>
                  </label>
                </li>
              ))}
            </ul>
            <label className="block text-xs text-zinc-400">
              <span className="flex justify-between">Shift in time <span className="text-violet-400">{shiftSeconds.toFixed(2)} s</span></span>
              <input type="range" min="-5" max="5" step="0.01" value={shiftSeconds} onChange={event => setShiftSeconds(Number(event.target.value))} className="w-full" />
            </label>
            <label className="block text-xs text-zinc-400">
              Exact shift in seconds
              <input type="number" step="0.01" min="-600" max="600" value={shiftSeconds} onChange={event => setShiftSeconds(Number(event.target.value) || 0)}
                className="mt-1 w-28 px-2 py-1 bg-zinc-950 border border-zinc-800 rounded-lg text-xs text-zinc-200 block" />
            </label>
            <button type="button" onClick={addNotes} className={smallButton}>Add the notes</button>
          </>
        )}
        {added && <p role="status" className="text-xs text-emerald-400">{added}</p>}
        {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
      </div>
    </details>
  );
}
