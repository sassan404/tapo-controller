import { ReactNode, useId } from 'react';
import { Hint, HintText } from '../components/Hint';
import { MusicChoices, SpectrumBands, WAVE_START_LABELS } from './musicChoices';
import { HINTS } from './musicHints';

export const rowClassName = 'flex flex-col sm:flex-row sm:items-start gap-1 sm:gap-3';
export const labelClassName = 'w-28 shrink-0 text-sm text-zinc-400 sm:pt-1.5';

/** The name of a row of choices, with an explanation beside it. Its id names only the text. */
export function RowLabel({ id, label, hint }: { id?: string; label: string; hint: HintText }) {
  return (
    <span className={`${labelClassName} flex items-center gap-1.5`}>
      <span id={id}>{label}</span>
      <Hint about={label} hint={hint} />
    </span>
  );
}

/** One part of the Music tab, with its name and what it decides. */
export function MusicSection({ title, explanation, children }: { title: string; explanation: string; children: ReactNode }) {
  const titleId = useId();
  return (
    <section aria-labelledby={titleId} className="bg-zinc-900/50 rounded-xl p-4 space-y-4">
      <div>
        <h3 id={titleId} className="text-sm font-medium text-zinc-200">{title}</h3>
        <p className="mt-0.5 text-xs text-zinc-500">{explanation}</p>
      </div>
      {children}
    </section>
  );
}

const BEAT_COUNTS = [1, 2, 4] as const;

export function BeatCountChoice({ label, hint, value, onChange }: {
  label: string;
  hint: HintText;
  value: number;
  onChange: (beats: 1 | 2 | 4) => void;
}) {
  const labelId = useId();
  return (
    <div className={rowClassName}>
      <RowLabel id={labelId} label={label} hint={hint} />
      <div role="group" aria-labelledby={labelId} className="flex flex-wrap gap-1">
        {BEAT_COUNTS.map(beats => (
          <Choice key={beats} label={`${beats} ${beats === 1 ? 'beat' : 'beats'}`} pressed={value === beats} onClick={() => onChange(beats)} />
        ))}
      </div>
    </div>
  );
}

export function Choice({ label, pressed, onClick, disabled, children }: {
  label: string;
  pressed: boolean;
  onClick: () => void;
  disabled?: boolean;
  children?: ReactNode;
}) {
  return (
    <button type="button" aria-pressed={pressed} onClick={onClick} disabled={disabled}
      className={`flex items-center gap-1.5 px-3 py-1.5 text-xs rounded-lg transition-colors ${pressed ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'} ${disabled ? 'opacity-50 cursor-not-allowed' : ''}`}>
      {label}{children}
    </button>
  );
}

export function Slider({ label, value, onChange, disabled, note, hint, light, lowest = 0, highest = 100, step = 1, format = number => `${number}%` }: {
  label: string;
  value: number;
  onChange: (value: number) => void;
  disabled?: boolean;
  note?: string;
  hint?: HintText;
  /** Shows beside the name when its sound is heard. */
  light?: ReactNode;
  lowest?: number;
  highest?: number;
  step?: number;
  format?: (value: number) => string;
}) {
  const id = useId();
  const dimmedClassName = disabled ? 'opacity-50' : '';
  return (
    <div className="flex-1 min-w-[140px]">
      <div className="flex items-center gap-1.5 mb-2 text-sm text-zinc-400">
        <label htmlFor={id} className={dimmedClassName}>{label}{note && <span className="ml-1 text-xs text-zinc-500">({note})</span>}</label>
        {hint && <Hint about={label} hint={hint} />}
        {light}
        <span className={`ml-auto whitespace-nowrap font-medium text-violet-400 ${dimmedClassName}`}>{format(value)}</span>
      </div>
      <input id={id} type="range" aria-valuetext={format(value)} min={lowest} max={highest} step={step} value={value} disabled={disabled}
        onChange={event => onChange(Number(event.target.value))}
        className={`w-full disabled:cursor-not-allowed ${dimmedClassName}`} />
    </div>
  );
}

/** How quickly flashes fade and colors change. A look or rule without a value keeps its older timing,
 * so the handle waits in the middle until it is moved. */
export function SmoothnessSlider({ value, onChange }: { value: number | null; onChange: (value: number) => void }) {
  return (
    <Slider label="Sharp ↔ Smooth" hint={HINTS.smoothness} value={value ?? 50} onChange={onChange}
      format={number => value === null ? 'Older timing' : `${number}%`} />
  );
}

/** The controls used only by the selected music style. Hit strength is with the detection, in DetectSection. */
export function MusicStyleSettings({ choices, onChange }: {
  choices: MusicChoices;
  onChange: (changed: Partial<MusicChoices>) => void;
}) {
  const startChoices = (
    <div className={rowClassName}>
      <RowLabel id="wave-start" label="Start from" hint={HINTS.startFrom} />
      <div role="group" aria-labelledby="wave-start" className="flex flex-wrap gap-1">
        {Object.entries(WAVE_START_LABELS).map(([start, label]) => (
          <Choice key={start} label={label} pressed={choices.wave_start === start}
            onClick={() => onChange({ wave_start: start as MusicChoices['wave_start'] })} />
        ))}
      </div>
    </div>
  );
  const speed = (
    <div className="flex flex-wrap gap-4">
      <Slider label="Speed" hint={HINTS.speed} value={choices.wave_speed} lowest={10} highest={45} step={1} format={value => `${value} segments/s`}
        onChange={wave_speed => onChange({ wave_speed })} />
    </div>
  );
  switch (choices.style) {
    case 'wave':
      return (
        <div className="space-y-3">
          {startChoices}
          {speed}
          <BeatCountChoice label="Wave every" hint={HINTS.waveEvery} value={choices.beats_per_color} onChange={beats_per_color => onChange({ beats_per_color })} />
        </div>
      );
    case 'ripple':
      return (
        <div className="space-y-3">
          {startChoices}
          {speed}
          <div className="flex flex-wrap gap-4">
            <Slider label="Tail" hint={HINTS.tail} value={choices.ripple_tail} lowest={6} highest={20} step={1}
              format={value => `${value} segments`} onChange={ripple_tail => onChange({ ripple_tail })} />
          </div>
        </div>
      );
    case 'trail':
      return (
        <div className="space-y-3">
          <div className={rowClassName}>
            <RowLabel id="trail-follow" label="Follow" hint={HINTS.trailSound} />
            <div role="group" aria-labelledby="trail-follow" className="flex flex-wrap gap-1">
              {(['volume', 'bass', 'middle', 'high'] as const).map(sound => (
                <Choice key={sound} label={sound[0].toUpperCase() + sound.slice(1)}
                  pressed={choices.trail_sounds === sound} onClick={() => onChange({ trail_sounds: sound })} />
              ))}
            </div>
          </div>
          {startChoices}
          {speed}
        </div>
      );
    case 'sparkle':
      return (
        <div className="space-y-3">
          <div className="flex flex-wrap gap-4">
            <Slider label="Lights per hit" hint={HINTS.sparkleCount} value={choices.sparkle_count} lowest={1} highest={6} step={1}
              format={value => `${value}`} onChange={sparkle_count => onChange({ sparkle_count })} />
          </div>
        </div>
      );
    case 'spectrum':
      return (
        <div className={rowClassName}>
          <RowLabel id="spectrum-bands" label="Bands" hint={HINTS.bands} />
          <div role="group" aria-labelledby="spectrum-bands" className="flex flex-wrap gap-1">
            {([3, 8, 16] as const).map((bands: SpectrumBands) => (
              <Choice key={bands} label={`${bands}`} pressed={choices.spectrum_bands === bands}
                onClick={() => onChange({ spectrum_bands: bands })} />
            ))}
          </div>
        </div>
      );
    default:
      return null;
  }
}

/** One pattern to pick, with what it does. */
export function PatternCard({ name, description, goodFor, preview, pressed, onClick }: {
  name: string;
  description: string;
  /** The music that it suits. */
  goodFor?: string;
  preview?: ReactNode;
  /** Left out for a card that adds something instead of choosing it. */
  pressed?: boolean;
  onClick: () => void;
}) {
  return (
    <button type="button" aria-pressed={pressed} onClick={onClick}
      className={`flex min-w-[130px] flex-1 flex-col items-start rounded-lg px-3 py-2 text-left transition-colors ${pressed ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}>
      {preview && <span className="mb-1.5 block w-full">{preview}</span>}
      <span className="text-xs font-medium">{name}</span>
      <span className={`mt-1 text-[10px] leading-tight ${pressed ? 'text-violet-100' : 'text-zinc-400'}`}>
        {description}{goodFor && ` Good for ${goodFor}.`}
      </span>
    </button>
  );
}
