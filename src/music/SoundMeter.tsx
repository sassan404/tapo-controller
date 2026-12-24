import { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Mic, MonitorSpeaker } from 'lucide-react';
import { Hint } from '../components/Hint';
import { NOTE_NAMES } from './musicChoices';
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
  /** Kick, snare and hi-hat. */
  drum_hit_counts: [number, number, number];
  drop_count: number;
  build_up: number;
  quiet_break: number;
  bar_count: number;
  /** 1 to 3 or 4. */
  beat_in_bar: number | null;
  bass_note: number | null;
  bass_note_level: number;
  chord: { root: number; minor: boolean } | null;
  chord_level: number;
  own_range: number;
  own_range_hit_count: number;
  paused: boolean;
  loud_jump_count: number;
  /** 0 calm to 1 lively. */
  energy: number;
  sides: [number, number];
  /** 0 to 1, and not compared with the song. */
  loudness: number;
  problem: string;
}

/** What lights up for a moment when it is heard. */
export type HeardMoment = 'beat' | 'bar' | 'bass' | 'middle' | 'high' | 'kick' | 'snare' | 'hi_hat' | 'drop' | 'own' | 'loud_jump';

function momentCounts(sound: SoundEvent): Record<HeardMoment, number> {
  const [bass, middle, high] = sound.hit_counts;
  const [kick, snare, hi_hat] = sound.drum_hit_counts;
  return {
    beat: sound.beat_count, bar: sound.bar_count, bass, middle, high, kick, snare, hi_hat, drop: sound.drop_count,
    own: sound.own_range_hit_count, loud_jump: sound.loud_jump_count,
  };
}

const BEAT_LIGHT_MILLISECONDS = 120;
const LEVEL_LABELS = { volume: 'Volume', bass: 'Bass', middle: 'Middle', high: 'High' } as const;
/** A drop or a sudden loud moment is rare and important, so it stays lit for longer. */
const RARE_LIGHT_MILLISECONDS = 1000;

function noteLabel(note: number | null): string {
  return note === null || note < 0 || note > 11 ? '–' : NOTE_NAMES[note];
}

function keyLabel(key: SoundEvent['key']): string {
  if (!key) return 'No key yet';
  return `${NOTE_NAMES[key.tonic % 12]} ${key.minor ? 'minor' : 'major'}`;
}

function chordLabel(chord: SoundEvent['chord']): string {
  return chord ? `${NOTE_NAMES[chord.root % 12]}${chord.minor ? 'm' : ''}` : '–';
}

function sourceClassName(source: SoundSource | null): string {
  if (!source) return 'text-zinc-500';
  return source.kind === 'room' ? 'text-red-400' : 'text-emerald-400';
}

/** What the app listens to now, or null while it does not listen. */
function useHeardSource(): SoundSource | null {
  const [source, setSource] = useState<SoundSource | null>(null);
  useEffect(() => {
    const levelsListening = listen<SoundEvent>('sound-levels', event => {
      const heard = event.payload.source;
      // The same object keeps the many events from drawing it again
      setSource(current => (current?.kind === heard.kind ? current : heard));
    });
    const stopListening = listen('sound-stopped', () => setSource(null));
    return () => {
      levelsListening.then(stop => stop());
      stopListening.then(stop => stop());
    };
  }, []);
  return source;
}

/** Says in the title bar while the app listens, also on other screens. */
export function ListeningIndicator() {
  const source = useHeardSource();
  if (!source) return null;
  const usesMicrophone = source.kind === 'room';
  return (
    <span role="status" className={`flex items-center gap-1 text-xs font-medium ${sourceClassName(source)}`}>
      {usesMicrophone ? <Mic size={12} /> : <MonitorSpeaker size={12} />}
      {usesMicrophone ? 'Microphone on' : 'Listening'}
    </span>
  );
}

/** What the app listens to, or that it does not listen. */
function SourceLabel({ source }: { source: SoundSource | null }) {
  const usesMicrophone = source?.kind === 'room';
  return (
    <span className={`flex min-w-0 shrink-0 items-center gap-1.5 text-xs font-medium ${sourceClassName(source)}`}>
      {usesMicrophone ? <Mic size={14} /> : <MonitorSpeaker size={14} />}
      {!source ? 'Not listening' : usesMicrophone ? 'Microphone on' : 'Listening to this computer'}
    </span>
  );
}

/** Says whether the app listens, beside something that shows what it hears. */
export function ListeningState() {
  return <SourceLabel source={useHeardSource()} />;
}

/** What the app hears now, or null while it does not listen, and what was just heard. */
export function useSound() {
  const [sound, setSound] = useState<SoundEvent | null>(null);
  const [lit, setLit] = useState<Partial<Record<HeardMoment, boolean>>>({});
  const lastCounts = useRef<Record<HeardMoment, number> | null>(null);
  const timeouts = useRef<Partial<Record<HeardMoment, ReturnType<typeof setTimeout>>>>({});

  useEffect(() => {
    const levelsListening = listen<SoundEvent>('sound-levels', ({ payload }) => {
      setSound(payload);
      const counts = momentCounts(payload);
      const last = lastCounts.current;
      lastCounts.current = counts;
      if (!last) return;
      for (const moment of Object.keys(counts) as HeardMoment[]) {
        // Another input counts from the start again
        if (counts[moment] <= last[moment]) continue;
        setLit(lights => ({ ...lights, [moment]: true }));
        clearTimeout(timeouts.current[moment]);
        timeouts.current[moment] = setTimeout(
          () => setLit(lights => ({ ...lights, [moment]: false })),
          moment === 'drop' || moment === 'loud_jump' ? RARE_LIGHT_MILLISECONDS : BEAT_LIGHT_MILLISECONDS,
        );
      }
    });
    const stopListening = listen('sound-stopped', () => {
      lastCounts.current = null;
      setSound(null);
    });
    return () => {
      Object.values(timeouts.current).forEach(clearTimeout);
      levelsListening.then(stop => stop());
      stopListening.then(stop => stop());
    };
  }, []);

  return { sound, lit };
}

/** Whether music has played for this long without any of these sounds. */
export function useNotHeard(moments: HeardMoment[], milliseconds: number): boolean {
  const [isMissing, setIsMissing] = useState(false);
  const wanted = moments.join(' ');
  useEffect(() => {
    let lastCount: number | null = null;
    let since = performance.now();
    setIsMissing(false);
    const levelsListening = listen<SoundEvent>('sound-levels', ({ payload }) => {
      const counts = momentCounts(payload);
      const count = (wanted.split(' ') as HeardMoment[]).reduce((sum, moment) => sum + counts[moment], 0);
      const now = performance.now();
      // Silence says nothing about the music
      if (count !== lastCount || payload.silent || payload.paused) since = now;
      lastCount = count;
      setIsMissing(now - since >= milliseconds);
    });
    const stopListening = listen('sound-stopped', () => {
      lastCount = null;
      setIsMissing(false);
    });
    return () => {
      levelsListening.then(stop => stop());
      stopListening.then(stop => stop());
    };
  }, [wanted, milliseconds]);
  return isMissing;
}

/** Flashes beside a setting whenever its sound is heard. */
export function HeardLight({ of }: { of: HeardMoment[] }) {
  const { lit } = useSound();
  return (
    <span aria-hidden="true"
      className={`w-2.5 h-2.5 shrink-0 rounded-full transition-colors duration-75 ${of.some(moment => lit[moment]) ? 'bg-amber-300' : 'bg-zinc-700'}`} />
  );
}

/** One line of what the app hears, which says first whether the microphone is on. */
export function CompactSoundMeter() {
  const { sound, lit } = useSound();
  const volume = Math.round((sound?.levels.volume ?? 0) * 100);
  return (
    <div className="flex items-center gap-2">
      <SourceLabel source={sound?.source ?? null} />
      {sound?.problem ? <span title={sound.problem} className="truncate text-amber-400">{sound.problem}</span> : (
        <>
          <span aria-hidden="true" className={`w-3 h-3 shrink-0 rounded-full transition-colors duration-75 ${lit.beat ? 'bg-amber-300' : 'bg-zinc-800'}`} />
          <div role="meter" aria-label="Volume" aria-valuemin={0} aria-valuemax={100} aria-valuenow={volume}
            className="flex-1 min-w-0 h-1.5 bg-zinc-800 rounded-full overflow-hidden">
            <div className="h-full bg-violet-500" style={{ width: `${volume}%` }} />
          </div>
          <span className="w-14 shrink-0 text-right text-zinc-400">{sound?.tempo ? `${Math.round(sound.tempo.beats_per_minute)} BPM` : ''}</span>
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

function MomentLight({ label, isLit }: { label: string; isLit: boolean }) {
  return (
    <span className="flex items-center gap-1 text-xs text-zinc-500">
      <span aria-hidden="true" className={`w-2 h-2 rounded-full transition-colors duration-75 ${isLit ? 'bg-amber-300' : 'bg-zinc-800'}`} />
      {label}
    </span>
  );
}

/** Shows what the app hears, and clearly says whether it listens. It rests at zero without sound, and keeps its height, so that it moves nothing. */
export function SoundMeter() {
  const { sound, lit } = useSound();
  const mood = sound?.mood ?? 0;
  const moodWidth = Math.min(1, Math.abs(mood)) * 50;
  const tempo = sound?.tempo ? `${Math.round(sound.tempo.beats_per_minute)} BPM${sound.tempo.steady ? ', steady' : ''}` : sound ? 'No tempo yet' : 'Tempo: –';
  return (
    <div role="group" aria-label="What the app hears" className="space-y-1.5">
      <div className="flex items-center gap-2 h-5">
        <p role="status"><SourceLabel source={sound?.source ?? null} /></p>
        <Hint about="the sound meter" hint={HINTS.meter} />
        <span className="ml-auto text-xs text-zinc-500">Beat</span>
        <span aria-hidden="true" className={`w-5 h-5 shrink-0 rounded-full transition-colors duration-75 ${lit.beat ? 'bg-amber-300' : 'bg-zinc-800'}`} />
      </div>
      {(Object.keys(LEVEL_LABELS) as (keyof typeof LEVEL_LABELS)[]).map(key => (
        <LevelRow key={key} label={LEVEL_LABELS[key]} value={sound?.levels[key] ?? 0} hitLit={key === 'volume' ? undefined : lit[key] === true} />
      ))}
      <LevelRow label="Drums" value={sound?.drums ?? 0} />
      <LevelRow label="Melody" value={sound?.melody ?? 0} />
      <LevelRow label="My range" value={sound?.own_range ?? 0} hitLit={lit.own === true} />
      <LevelRow label="Build-up" value={sound?.build_up ?? 0} />
      <LevelRow label="Energy" value={sound?.energy ?? 0} />
      <LevelRow label="Left" value={sound?.sides[0] ?? 0} />
      <LevelRow label="Right" value={sound?.sides[1] ?? 0} />
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <MomentLight label="Kick" isLit={lit.kick === true} />
        <MomentLight label="Snare" isLit={lit.snare === true} />
        <MomentLight label="Hi-hat" isLit={lit.hi_hat === true} />
        <MomentLight label="Break" isLit={(sound?.quiet_break ?? 0) > 0.5} />
        <MomentLight label="Drop" isLit={lit.drop === true} />
        <MomentLight label="Loud" isLit={lit.loud_jump === true} />
        <MomentLight label="Pause" isLit={sound?.paused === true} />
        <span className="ml-auto flex items-center gap-1 text-xs text-zinc-500">
          Bar
          {[1, 2, 3, 4].map(beat => (
            <span key={beat} aria-hidden="true"
              className={`w-3 text-center rounded-sm ${sound?.beat_in_bar === beat ? (beat === 1 ? 'bg-amber-300 text-zinc-900' : 'bg-zinc-600 text-zinc-100') : ''}`}>{beat}</span>
          ))}
        </span>
      </div>
      <div className="flex items-center gap-2">
        <span className="w-14 shrink-0 text-xs text-zinc-500">Mood</span>
        <span aria-hidden="true" className="w-2 shrink-0" />
        <div role="meter" aria-label="Mood from cool to warm" aria-valuemin={-1} aria-valuemax={1} aria-valuenow={Math.round(mood * 100) / 100}
          className="relative flex-1 h-1.5 bg-zinc-800 rounded-full overflow-hidden">
          <span aria-hidden="true" className="absolute left-1/2 top-0 h-full w-px bg-zinc-600" />
          <span aria-hidden="true" className={`absolute top-0 h-full ${mood >= 0 ? 'bg-amber-400' : 'bg-sky-400'}`}
            style={{ width: `${moodWidth}%`, left: mood >= 0 ? '50%' : `${50 - moodWidth}%` }} />
        </div>
        <span className="w-10 shrink-0 text-right text-xs text-zinc-500">{!sound ? '–' : mood > 0.05 ? 'Warm' : mood < -0.05 ? 'Cool' : 'Calm'}</span>
      </div>
      {/* A problem takes the place of the notes and tempo */}
      <div className="h-8 overflow-y-auto text-xs leading-4 text-zinc-400">
        {sound?.problem ? <p role="alert" className="text-amber-400">{sound.problem}</p> : (
          <div className="flex flex-wrap gap-x-3">
            <span>Note: <span className="font-medium text-zinc-200">{noteLabel(sound?.note ?? null)}</span></span>
            <span>Bass: <span className="font-medium text-zinc-200">{noteLabel(sound?.bass_note ?? null)}</span></span>
            <span>Chord: <span className="font-medium text-zinc-200">{chordLabel(sound?.chord ?? null)}</span></span>
            <span>Key: <span className="font-medium text-zinc-200">{sound ? keyLabel(sound.key) : '–'}</span></span>
            <span>{tempo}</span>
          </div>
        )}
      </div>
    </div>
  );
}
