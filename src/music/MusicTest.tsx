import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { LightDelayCalibration } from './LightDelayCalibration';
import { stopMusic, useLiveOutput } from './liveOutput';
import { SoundMeter, SoundSource } from './SoundMeter';
import { SpeedTest } from './SpeedTest';

// shortcut: temporary screen for part 1 of the music work, replaced by the Music tab in part 2

interface Microphone {
  id: string;
  name: string;
}

const cardClassName = 'bg-zinc-900/50 rounded-xl p-4 space-y-3';

export function MusicTest({ ip }: { ip: string }) {
  const live = useLiveOutput(ip);
  const [sourceKind, setSourceKind] = useState<SoundSource['kind']>('this_computer');
  const [microphoneId, setMicrophoneId] = useState('');
  const [microphones, setMicrophones] = useState<Microphone[]>([]);
  const [listening, setListening] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    invoke<Microphone[]>('microphones').then(setMicrophones).catch(listError => setError(String(listError)));
  }, []);

  // Never listens outside this screen
  useEffect(() => () => { invoke('stop_listening'); }, []);

  const source: SoundSource = sourceKind === 'room'
    ? { kind: 'room', microphone_id: microphoneId || null }
    : { kind: 'this_computer' };

  const startListening = async (newSource: SoundSource) => {
    await invoke('start_listening', { source: newSource });
    setListening(true);
  };

  const toggleListening = async () => {
    if (listening) {
      await invoke('stop_listening');
      setListening(false);
    } else {
      await startListening(source);
    }
  };

  const changeSource = (newSource: SoundSource) => {
    setSourceKind(newSource.kind);
    if (newSource.kind === 'room') setMicrophoneId(newSource.microphone_id ?? '');
    if (listening) startListening(newSource);
  };

  return (
    <>
      <section aria-label="Sound" className={cardClassName}>
        <fieldset className="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm">
          <legend className="sr-only">Listen to</legend>
          <span className="text-zinc-400">Listen to:</span>
          <label className="flex items-center gap-1.5">
            <input type="radio" name="sound-source" checked={sourceKind === 'this_computer'}
              onChange={() => changeSource({ kind: 'this_computer' })} />
            This computer
          </label>
          <label className="flex items-center gap-1.5">
            <input type="radio" name="sound-source" checked={sourceKind === 'room'}
              onChange={() => changeSource({ kind: 'room', microphone_id: microphoneId || null })} />
            Room
          </label>
        </fieldset>
        {sourceKind === 'room' && (
          <label className="block text-sm text-zinc-400">
            Microphone
            <select value={microphoneId} onChange={event => changeSource({ kind: 'room', microphone_id: event.target.value || null })}
              className="mt-1 w-full px-2 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200">
              <option value="">Default microphone</option>
              {microphones.map(microphone => <option key={microphone.id} value={microphone.id}>{microphone.name}</option>)}
            </select>
          </label>
        )}
        <button type="button" onClick={toggleListening}
          className="px-4 py-2 text-sm font-medium rounded-lg bg-violet-600 hover:bg-violet-500">
          {listening ? 'Stop listening' : 'Listen'}
        </button>
        <SoundMeter />
        {error && <p role="alert" className="text-xs text-red-400 break-words">{error}</p>}
      </section>

      <section aria-label="Speed test" className={cardClassName}>
        <h2 className="text-sm text-zinc-400">Speed test</h2>
        <SpeedTest ip={ip} running={live.running} />
      </section>

      <section aria-label="Light delay" className={cardClassName}>
        <h2 className="text-sm text-zinc-400">Light delay</h2>
        <LightDelayCalibration ip={ip} running={live.running} onStart={() => invoke('start_calibration', { req: { ip } })} />
      </section>

      {live.running && (
        <button type="button" onClick={() => stopMusic(ip)}
          className="w-full py-2.5 text-sm font-medium rounded-lg bg-zinc-800 hover:bg-zinc-700">
          Stop and give the lights back
        </button>
      )}
      {!live.running && live.message && <p role="status" className="text-xs text-amber-400">{live.message}</p>}
    </>
  );
}
