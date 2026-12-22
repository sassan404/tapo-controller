import type { ReactNode } from 'react';
import { MusicChoices, SpectrumBands, STYLE_DESCRIPTIONS, STYLE_LABELS } from './musicChoices';

export const rowClassName = 'flex flex-col sm:flex-row sm:items-start gap-1 sm:gap-3';
export const labelClassName = 'w-24 shrink-0 text-sm text-zinc-400 sm:pt-1.5';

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

export function Slider({ label, value, onChange, disabled, note, lowest = 0, highest = 100, step = 1, format = number => `${number}%` }: {
  label: string;
  value: number;
  onChange: (value: number) => void;
  disabled?: boolean;
  note?: string;
  lowest?: number;
  highest?: number;
  step?: number;
  format?: (value: number) => string;
}) {
  return (
    <label className={`block flex-1 min-w-[140px] ${disabled ? 'opacity-50' : ''}`}>
      <span className="flex items-center justify-between gap-2 mb-2 text-sm text-zinc-400">
        <span>{label}{note && <span className="ml-1 text-xs text-zinc-500">({note})</span>}</span>
        <span className="font-medium text-violet-400">{format(value)}</span>
      </span>
      <input type="range" min={lowest} max={highest} step={step} value={value} disabled={disabled}
        onChange={event => onChange(Number(event.target.value))}
        className="w-full disabled:cursor-not-allowed" />
    </label>
  );
}

/** How quickly flashes fade and colors change. A look or rule without a value keeps its older timing,
 * so the handle waits in the middle until it is moved. */
export function SmoothnessSlider({ value, onChange }: { value: number | null; onChange: (value: number) => void }) {
  return (
    <Slider label="Sharp ↔ Smooth" value={value ?? 50} onChange={onChange}
      format={number => value === null ? 'Older timing' : `${number}%`} />
  );
}

const STARTS = {
  center: 'Center',
  ends: 'Both ends',
  start: 'Start',
  end: 'End',
} as const;

/** The controls used only by the selected music style. */
export function MusicStyleSettings({ choices, onChange }: {
  choices: MusicChoices;
  onChange: (changed: Partial<MusicChoices>) => void;
}) {
  const startChoices = (
    <div className={rowClassName}>
      <span className={labelClassName} id="wave-start">Start from</span>
      <div role="group" aria-labelledby="wave-start" className="flex flex-wrap gap-1">
        {Object.entries(STARTS).map(([start, label]) => (
          <Choice key={start} label={label} pressed={choices.wave_start === start}
            onClick={() => onChange({ wave_start: start as MusicChoices['wave_start'] })} />
        ))}
      </div>
    </div>
  );
  const speed = (
    <div className="flex flex-wrap gap-4">
      <Slider label="Speed" value={choices.wave_speed} lowest={10} highest={45} step={1} format={value => `${value} segments/s`}
        onChange={wave_speed => onChange({ wave_speed })} />
    </div>
  );
  const hitStrength = (
    <div className="flex flex-wrap gap-4">
      <Slider label="Hit strength" value={choices.hit_threshold} lowest={1.5} highest={12} step={0.1}
        format={value => `${value.toFixed(1)}×`} note="higher means fewer hits"
        onChange={hit_threshold => onChange({ hit_threshold })} />
    </div>
  );

  switch (choices.style) {
    case 'wave':
      return (
        <div className="space-y-3">
          {startChoices}
          {speed}
          <div className={rowClassName}>
            <span className={labelClassName} id="wave-every">Wave every</span>
            <div role="group" aria-labelledby="wave-every" className="flex flex-wrap gap-1">
              {([1, 2, 4] as const).map(beats => (
                <Choice key={beats} label={`${beats} ${beats === 1 ? 'beat' : 'beats'}`}
                  pressed={choices.beats_per_color === beats} onClick={() => onChange({ beats_per_color: beats })} />
              ))}
            </div>
          </div>
        </div>
      );
    case 'ripple':
      return (
        <div className="space-y-3">
          {startChoices}
          {speed}
          <div className="flex flex-wrap gap-4">
            <Slider label="Tail" value={choices.ripple_tail} lowest={6} highest={20} step={1}
              format={value => `${value} segments`} onChange={ripple_tail => onChange({ ripple_tail })} />
          </div>
        </div>
      );
    case 'trail':
      return (
        <div className="space-y-3">
          <div className={rowClassName}>
            <span className={labelClassName} id="trail-follow">Follow</span>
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
            <Slider label="Lights per hit" value={choices.sparkle_count} lowest={1} highest={6} step={1}
              format={value => `${value}`} onChange={sparkle_count => onChange({ sparkle_count })} />
          </div>
          {hitStrength}
        </div>
      );
    case 'drums':
      return hitStrength;
    case 'spectrum':
      return (
        <div className={rowClassName}>
          <span className={labelClassName} id="spectrum-bands">Bands</span>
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

export function StyleChoice({ style, pressed, onClick }: {
  style: MusicChoices['style'];
  pressed: boolean;
  onClick: () => void;
}) {
  return (
    <button type="button" aria-pressed={pressed} onClick={onClick}
      className={`flex min-w-[112px] flex-1 flex-col items-start rounded-lg px-3 py-2 text-left transition-colors ${pressed ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}>
      <span className="text-xs font-medium">{STYLE_LABELS[style]}</span>
      <span className={`mt-1 text-[10px] leading-tight ${pressed ? 'text-violet-100' : 'text-zinc-500'}`}>{STYLE_DESCRIPTIONS[style]}</span>
    </button>
  );
}
