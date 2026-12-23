import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Mic, MonitorSpeaker } from 'lucide-react';
import { Hint } from '../components/Hint';
import { HINTS } from './musicHints';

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

function LevelRow({ label, value, hitLit }: {
  label: string;
  /** 0 to 1. */
  value: number;
  /** Left out for a level without a hit light. */
  hitLit?: boolean;
}) {
  const percent = Math.round(value * 100);
  return (
    <div className="flex items-center gap-2">
      <span className="w-14 shrink-0 text-xs text-zinc-500">{label}</span>
      <span aria-hidden="true"
        className={`w-2 h-2 shrink-0 rounded-full transition-colors duration-75 ${hitLit === undefined ? '' : hitLit ? 'bg-amber-300' : 'bg-zinc-800'}`} />
      <div role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}
        className="flex-1 h-1.5 bg-zinc-800 rounded-full overflow-hidden">
        <div className="h-full bg-violet-500" style={{ width: `${percent}%` }} />
      </div>
    </div>
  );
}

/** Shows what the app hears, and clearly says while it listens. It keeps its height, so that it moves nothing. */
export function SoundMeter() {
  const { sound, beatLit, hitLights } = useSound();
  const usesMicrophone = sound?.source.kind === 'room';
  const mood = sound?.mood ?? 0;
  const moodWidth = Math.min(1, Math.abs(mood)) * 50;
  const tempo = sound?.tempo ? `${Math.round(sound.tempo.beats_per_minute)} BPM${sound.tempo.steady ? ', steady' : ''}` : 'No tempo yet';
  return (
    <div role="group" aria-label="What the app hears" className="space-y-1.5">
      <div className="flex items-center gap-2 h-5">
        <p role="status" className={`flex min-w-0 items-center gap-1.5 text-xs font-medium ${!sound ? 'text-zinc-500' : usesMicrophone ? 'text-red-400' : 'text-emerald-400'}`}>
          {usesMicrophone ? <Mic size={14} /> : <MonitorSpeaker size={14} />}
          {!sound ? 'Starting to listen...' : usesMicrophone ? 'Microphone on' : 'Listening to this computer'}
        </p>
        <Hint about="the sound meter" hint={HINTS.meter} />
        <span className="ml-auto text-xs text-zinc-500">Beat</span>
        <span aria-hidden="true" className={`w-5 h-5 shrink-0 rounded-full transition-colors duration-75 ${beatLit ? 'bg-amber-300' : 'bg-zinc-800'}`} />
      </div>
      {(Object.keys(LEVEL_LABELS) as (keyof typeof LEVEL_LABELS)[]).map(key => (
        <LevelRow key={key} label={LEVEL_LABELS[key]} value={sound?.levels[key] ?? 0} hitLit={key === 'volume' ? undefined : hitLights[key]} />
      ))}
      <LevelRow label="Drums" value={sound?.drums ?? 0} />
      <LevelRow label="Melody" value={sound?.melody ?? 0} />
      <div className="flex items-center gap-2">
        <span className="w-14 shrink-0 text-xs text-zinc-500">Mood</span>
        <span aria-hidden="true" className="w-2 shrink-0" />
        <div role="meter" aria-label="Mood from cool to warm" aria-valuemin={-1} aria-valuemax={1} aria-valuenow={Math.round(mood * 100) / 100}
          className="relative flex-1 h-1.5 bg-zinc-800 rounded-full overflow-hidden">
          <span aria-hidden="true" className="absolute left-1/2 top-0 h-full w-px bg-zinc-600" />
          <span aria-hidden="true" className={`absolute top-0 h-full ${mood >= 0 ? 'bg-amber-400' : 'bg-sky-400'}`}
            style={{ width: `${moodWidth}%`, left: mood >= 0 ? '50%' : `${50 - moodWidth}%` }} />
        </div>
        <span className="w-10 shrink-0 text-right text-xs text-zinc-500">{mood > 0.05 ? 'Warm' : mood < -0.05 ? 'Cool' : 'Calm'}</span>
      </div>
      {/* A problem takes the place of the note and tempo */}
      <div className="h-8 overflow-y-auto text-xs leading-4 text-zinc-400">
        {sound?.problem ? <p role="alert" className="text-amber-400">{sound.problem}</p> : (
          <div className="flex flex-wrap gap-x-3">
            <span>Note: <span className="font-medium text-zinc-200">{noteLabel(sound?.note ?? null)}</span></span>
            <span>Key: <span className="font-medium text-zinc-200">{keyLabel(sound?.key ?? null)}</span></span>
            <span>{tempo}</span>
          </div>
        )}
      </div>
    </div>
  );
}
