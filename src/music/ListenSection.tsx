import { Sparkles } from 'lucide-react';
import { invoke } from '../invoke';
import { Hint } from '../components/Hint';
import { ViewLogsLink } from '../components/ViewLogsLink';
import { LightDelayCalibration } from './LightDelayCalibration';
import { stopMusic, useLiveOutput } from './liveOutput';
import { labelClassName, MusicSection, RowLabel, rowClassName } from './MusicStyleSettings';
import { MusicChoices, musicSettings } from './musicChoices';
import { HINTS } from './musicHints';
import { SaveMusicLook } from './SaveMusicLook';

export interface Microphone {
  id: string;
  name: string;
}

const SOURCE_LABELS = { this_computer: 'This computer', room: 'Room' };

/** Starts and stops the music, and chooses what the app listens to. */
export function ListenSection({ ip, live, choices, microphones, starting, error, onChange, onStart, onSurprise }: {
  ip: string;
  live: ReturnType<typeof useLiveOutput>;
  choices: MusicChoices;
  microphones: Microphone[];
  starting: boolean;
  error: string;
  onChange: (changed: Partial<MusicChoices>) => void;
  onStart: () => void;
  onSurprise: () => void;
}) {
  const musicPlays = live.activity === 'music';
  return (
    <MusicSection title="Listen" explanation="The app listens only while the music runs.">
      <div className="flex items-center gap-2">
        {musicPlays ? (
          <button type="button" onClick={() => stopMusic(ip)}
            className="flex-1 py-2.5 text-sm font-medium rounded-lg bg-zinc-800 hover:bg-zinc-700">
            Stop
          </button>
        ) : (
          <button type="button" onClick={onStart} disabled={starting}
            className="flex-1 py-2.5 text-sm font-medium rounded-lg bg-violet-600 enabled:hover:bg-violet-500 disabled:opacity-50">
            Start
          </button>
        )}
        <button type="button" onClick={onSurprise} disabled={starting}
          className="flex flex-1 items-center justify-center gap-1.5 py-2.5 text-sm font-medium rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50">
          <Sparkles size={14} /> Surprise me
        </button>
        <Hint about="Surprise me" hint={HINTS.surprise} />
      </div>
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error} <ViewLogsLink /></p>}
      {!musicPlays && live.musicMessage && <p role="status" className="text-xs text-amber-400">{live.musicMessage}</p>}

      <div className={rowClassName}>
        <RowLabel id="listen-to" label="Listen to" hint={HINTS.source} />
        <div role="radiogroup" aria-labelledby="listen-to" className="flex flex-wrap gap-x-4 gap-y-1 text-sm sm:pt-1.5">
          {(Object.keys(SOURCE_LABELS) as MusicChoices['sourceKind'][]).map(kind => (
            <label key={kind} className="flex items-center gap-1.5">
              <input type="radio" name="sound-source" checked={choices.sourceKind === kind} onChange={() => onChange({ sourceKind: kind })} />
              {SOURCE_LABELS[kind]}
            </label>
          ))}
        </div>
      </div>
      {choices.sourceKind === 'room' && (
        <label className={rowClassName}>
          <span className={labelClassName}>Microphone</span>
          <select value={choices.microphoneId} onChange={event => onChange({ microphoneId: event.target.value })}
            className="flex-1 min-w-0 px-2 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200">
            <option value="">Default microphone</option>
            {microphones.map(microphone => <option key={microphone.id} value={microphone.id}>{microphone.name}</option>)}
          </select>
        </label>
      )}

      <SaveMusicLook settings={musicSettings(choices)} />

      <details>
        <summary className="text-sm text-zinc-400 cursor-pointer">Setup: light delay</summary>
        <div className="mt-3 space-y-2">
          <LightDelayCalibration ip={ip} running={live.musicRunning} onStart={() => invoke('start_calibration', { req: { ip } })} />
          {live.musicRunning && <p className="text-xs text-zinc-500">Stop the music to start the click.</p>}
        </div>
      </details>
    </MusicSection>
  );
}
