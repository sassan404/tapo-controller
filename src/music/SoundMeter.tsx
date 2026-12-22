import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Mic, MonitorSpeaker } from 'lucide-react';

export type SoundSource = { kind: 'this_computer' } | { kind: 'room'; microphone_id: string | null };

interface SoundEvent {
  source: SoundSource;
  levels: { volume: number; bass: number; middle: number; high: number };
  hit_counts: [number, number, number];
  silent: boolean;
  beat_count: number;
  tempo: { beats_per_minute: number; steady: boolean } | null;
  note: number | null;
  note_clarity: number;
  chroma: number[];
  key: { tonic: number; minor: boolean } | null;
  mood: number;
  drums: number;
  melody: number;
  problem: string;
}

const BEAT_LIGHT_MILLISECONDS = 120;
const LEVEL_LABELS = { volume: 'Volume', bass: 'Bass', middle: 'Middle', high: 'High' } as const;
const HIT_RANGES = ['bass', 'middle', 'high'] as const;
const NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'] as const;

function noteLabel(note: number | null): string {
  return note === null || note < 0 || note > 11 ? 'No note' : NOTE_NAMES[note];
}

function keyLabel(key: SoundEvent['key']): string {
  if (!key) return 'No key yet';
  return `${NOTE_NAMES[key.tonic % 12]} ${key.minor ? 'minor' : 'major'}`;
}

/** Says in the title bar while the app listens, also on other screens. */
export function ListeningIndicator() {
  const [source, setSource] = useState<SoundSource | null>(null);

  useEffect(() => {
    const levelsListening = listen<SoundEvent>('sound-levels', event => setSource(event.payload.source));
    const stopListening = listen('sound-stopped', () => setSource(null));
    return () => {
      levelsListening.then(stop => stop());
      stopListening.then(stop => stop());
    };
  }, []);

  if (!source) return null;
  const usesMicrophone = source.kind === 'room';
  return (
    <span role="status" className={`flex items-center gap-1 text-xs font-medium ${usesMicrophone ? 'text-red-400' : 'text-emerald-400'}`}>
      {usesMicrophone ? <Mic size={12} /> : <MonitorSpeaker size={12} />}
      {usesMicrophone ? 'Microphone on' : 'Listening'}
    </span>
  );
}

/** What the app hears now, or null before it listens, and whether a beat was just heard. */
function useSound() {
  const [sound, setSound] = useState<SoundEvent | null>(null);
  const [beatLit, setBeatLit] = useState(false);
  const lastBeatCount = useRef(0);
  const beatTimeout = useRef<ReturnType<typeof setTimeout>>(undefined);
  const [hitLights, setHitLights] = useState<Record<(typeof HIT_RANGES)[number], boolean>>({ bass: false, middle: false, high: false });
  const lastHitCounts = useRef<[number, number, number]>([0, 0, 0]);
  const hitTimeouts = useRef<Partial<Record<(typeof HIT_RANGES)[number], ReturnType<typeof setTimeout>>>>({});

  useEffect(() => {
    const levelsListening = listen<SoundEvent>('sound-levels', event => {
      setSound(event.payload);
      if (event.payload.beat_count !== lastBeatCount.current) {
        lastBeatCount.current = event.payload.beat_count;
        setBeatLit(true);
        clearTimeout(beatTimeout.current);
        beatTimeout.current = setTimeout(() => setBeatLit(false), BEAT_LIGHT_MILLISECONDS);
      }
      event.payload.hit_counts.forEach((count, index) => {
        const range = HIT_RANGES[index];
        if (count === lastHitCounts.current[index]) return;
        lastHitCounts.current[index] = count;
        setHitLights(lights => ({ ...lights, [range]: true }));
        clearTimeout(hitTimeouts.current[range]);
        hitTimeouts.current[range] = setTimeout(
          () => setHitLights(lights => ({ ...lights, [range]: false })),
          BEAT_LIGHT_MILLISECONDS,
        );
      });
    });
    const stopListening = listen('sound-stopped', () => setSound(null));
    return () => {
      clearTimeout(beatTimeout.current);
      Object.values(hitTimeouts.current).forEach(clearTimeout);
      levelsListening.then(stop => stop());
      stopListening.then(stop => stop());
    };
  }, []);

  return { sound, beatLit, hitLights };
}

/** One line of what the app hears, which says first whether the microphone is on. */
export function CompactSoundMeter() {
  const { sound, beatLit } = useSound();
  if (!sound) return <span className="text-zinc-500">Starting to listen...</span>;

  const usesMicrophone = sound.source.kind === 'room';
  const volume = Math.round(sound.levels.volume * 100);
  return (
    <div className="flex items-center gap-2">
      <span className={`flex shrink-0 items-center gap-1.5 font-medium ${usesMicrophone ? 'text-red-400' : 'text-emerald-400'}`}>
        {usesMicrophone ? <Mic size={14} /> : <MonitorSpeaker size={14} />}
        {usesMicrophone ? 'Microphone on' : 'Listening to this computer'}
      </span>
      {sound.problem ? <span title={sound.problem} className="truncate text-amber-400">{sound.problem}</span> : (
        <>
          <span aria-hidden="true" className={`w-3 h-3 shrink-0 rounded-full transition-colors duration-75 ${beatLit ? 'bg-amber-300' : 'bg-zinc-800'}`} />
          <div role="meter" aria-label="Volume" aria-valuemin={0} aria-valuemax={100} aria-valuenow={volume}
            className="flex-1 min-w-0 h-1.5 bg-zinc-800 rounded-full overflow-hidden">
            <div className="h-full bg-violet-500" style={{ width: `${volume}%` }} />
          </div>
          <span className="w-14 shrink-0 text-right text-zinc-400">{sound.tempo ? `${Math.round(sound.tempo.beats_per_minute)} BPM` : ''}</span>
        </>
      )}
    </div>
  );
}

/** Shows what the app hears, and clearly says while it listens. */
export function SoundMeter() {
  const { sound, beatLit, hitLights } = useSound();
  if (!sound) return <p className="text-xs text-zinc-500">Starting to listen...</p>;

  const usesMicrophone = sound.source.kind === 'room';
  return (
    <div className="space-y-2">
      <p role="status" className={`flex items-center gap-1.5 text-xs font-medium ${usesMicrophone ? 'text-red-400' : 'text-emerald-400'}`}>
        {usesMicrophone ? <Mic size={14} /> : <MonitorSpeaker size={14} />}
        {usesMicrophone ? 'Microphone on' : 'Listening to this computer'}
      </p>
      <div className="flex items-center gap-3">
        <span aria-label={beatLit ? 'Beat' : 'Beat light'}
          className={`w-6 h-6 shrink-0 rounded-full transition-colors duration-75 ${beatLit ? 'bg-amber-300' : 'bg-zinc-800'}`} />
        <div className="flex-1 space-y-1 min-w-0">
          {(Object.keys(LEVEL_LABELS) as (keyof typeof LEVEL_LABELS)[]).map(key => {
            const label = LEVEL_LABELS[key];
            return (
            <div key={key} className="flex items-center gap-2">
              <span className="w-14 shrink-0 text-xs text-zinc-500">{label}</span>
              {key !== 'volume' && (
                <span aria-label={`${label} hit ${hitLights[key] ? 'heard' : 'light'}`}
                  className={`w-2 h-2 shrink-0 rounded-full transition-colors duration-75 ${hitLights[key] ? 'bg-amber-300' : 'bg-zinc-800'}`} />
              )}
              <div role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100}
                aria-valuenow={Math.round(sound.levels[key as keyof typeof LEVEL_LABELS] * 100)}
                className="flex-1 h-1.5 bg-zinc-800 rounded-full overflow-hidden">
                <div className="h-full bg-violet-500" style={{ width: `${sound.levels[key as keyof typeof LEVEL_LABELS] * 100}%` }} />
              </div>
            </div>
            );
          })}
        </div>
      </div>
      <div className="flex items-center gap-2">
        <span className="w-14 shrink-0 text-xs text-zinc-500">Drums</span>
        <div role="meter" aria-label="Drums" aria-valuemin={0} aria-valuemax={100}
          aria-valuenow={Math.round(sound.drums * 100)}
          className="flex-1 h-1.5 bg-zinc-800 rounded-full overflow-hidden">
          <div className="h-full bg-violet-500" style={{ width: `${sound.drums * 100}%` }} />
        </div>
      </div>
      <div className="flex items-center gap-2">
        <span className="w-14 shrink-0 text-xs text-zinc-500">Melody</span>
        <div role="meter" aria-label="Melody" aria-valuemin={0} aria-valuemax={100}
          aria-valuenow={Math.round(sound.melody * 100)}
          className="flex-1 h-1.5 bg-zinc-800 rounded-full overflow-hidden">
          <div className="h-full bg-violet-500" style={{ width: `${sound.melody * 100}%` }} />
        </div>
      </div>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-zinc-400">
        <span>Note: <span className="font-medium text-zinc-200">{noteLabel(sound.note)}</span></span>
        <span>Key: <span className="font-medium text-zinc-200">{keyLabel(sound.key)}</span></span>
      </div>
      <div className="flex items-center gap-2">
        <span className="w-14 shrink-0 text-xs text-zinc-500">Mood</span>
        <div role="meter" aria-label="Mood from cool to warm" aria-valuemin={-1} aria-valuemax={1}
          aria-valuenow={Math.round(sound.mood * 100) / 100}
          className="relative flex-1 h-1.5 bg-zinc-800 rounded-full overflow-hidden">
          <span aria-hidden="true" className="absolute left-1/2 top-0 h-full w-px bg-zinc-600" />
          <span aria-hidden="true"
            className={`absolute top-0 h-full ${sound.mood >= 0 ? 'bg-amber-400' : 'bg-sky-400'}`}
            style={{
              width: `${Math.min(1, Math.abs(sound.mood)) * 50}%`,
              left: sound.mood >= 0 ? '50%' : `${50 - Math.min(1, Math.abs(sound.mood)) * 50}%`,
            }} />
        </div>
        <span className="w-10 shrink-0 text-right text-zinc-500">{sound.mood > 0.05 ? 'Warm' : sound.mood < -0.05 ? 'Cool' : 'Calm'}</span>
      </div>
      <p className="text-xs text-zinc-400">
        {sound.tempo ? `${Math.round(sound.tempo.beats_per_minute)} BPM${sound.tempo.steady ? ', steady' : ''}` : 'No tempo yet'}
      </p>
      {sound.problem && <p role="alert" className="text-xs text-amber-400">{sound.problem}</p>}
    </div>
  );
}
