import { useState } from 'react';
import { EVOLVING_WORD, LIVE_WORD } from '../sceneDescriptions';

/** As surprise_generator.rs reads them. */
export interface SurpriseOptions {
  kind: 'any' | 'strip' | 'evolving' | 'live';
  colors:
    | { choice: 'any' }
    | { choice: 'scheme'; scheme: Scheme }
    | { choice: 'base_color'; hue: number; saturation: number };
  /** Null for any calm motion. */
  motion: string | null;
  slowest: number;
  fastest: number;
  mood: 'any' | 'calm' | 'vivid';
}

type Scheme = 'neighboring_hues' | 'opposite_hues' | 'evenly_spaced_hues' | 'shades_of_one_hue';

const OPTIONS_KEY = 'surprise-options';
export const DEFAULT_SURPRISE_OPTIONS: SurpriseOptions = {
  kind: 'any', colors: { choice: 'any' }, motion: null, slowest: 1, fastest: 5, mood: 'any',
};
const KIND_LABELS = { any: 'Any', strip: 'Still or moving', evolving: EVOLVING_WORD, live: LIVE_WORD };
const MOOD_LABELS = { any: 'Any', calm: 'Calm', vivid: 'Vivid' };
const COLOR_LABELS: Record<Scheme | 'any' | 'base_color', string> = {
  any: 'Any way',
  neighboring_hues: 'Neighboring hues',
  opposite_hues: 'Opposite hues',
  evenly_spaced_hues: 'Three evenly spaced hues',
  shades_of_one_hue: 'Shades of one hue',
  base_color: 'Around a color I pick',
};
// Never flicker
const MOTION_LABELS = { none: 'Still', breathe: 'Breathe', circulating: 'Circulating', chasing: 'Chasing', bloom: 'Bloom', stacking: 'Stacking' };

export function loadSurpriseOptions(): SurpriseOptions {
  try {
    return { ...DEFAULT_SURPRISE_OPTIONS, ...JSON.parse(localStorage.getItem(OPTIONS_KEY) ?? '{}') };
  } catch {
    return DEFAULT_SURPRISE_OPTIONS;
  }
}

/** Hue from 0 to 359 and saturation from 0 to 100 of a color such as #ff8800. */
function hueAndSaturation(hex: string) {
  const [red, green, blue] = [1, 3, 5].map(start => parseInt(hex.slice(start, start + 2), 16) / 255);
  const highest = Math.max(red, green, blue);
  const range = highest - Math.min(red, green, blue);
  let hue = 0;
  if (range > 0 && highest === red) hue = 60 * (((green - blue) / range + 6) % 6);
  else if (range > 0 && highest === green) hue = 60 * ((blue - red) / range + 2);
  else if (range > 0) hue = 60 * ((red - green) / range + 4);
  return { hue: Math.round(hue) % 360, saturation: highest === 0 ? 0 : Math.round((range / highest) * 100) };
}

function hexOf(hue: number, saturation: number) {
  const channel = (offset: number) => {
    const place = (offset + hue / 60) % 6;
    const value = 1 - (saturation / 100) * Math.min(Math.max(Math.min(place, 4 - place), 0), 1);
    return Math.round(value * 255).toString(16).padStart(2, '0');
  };
  return `#${channel(5)}${channel(3)}${channel(1)}`;
}

function Choices<Key extends string>({ label, labels, chosen, onChoose }: {
  label: string;
  labels: Record<Key, string>;
  chosen: Key;
  onChoose: (key: Key) => void;
}) {
  return (
    <div role="group" aria-label={label} className="flex flex-wrap items-center gap-1">
      <span className="w-full min-[400px]:w-20 text-xs text-zinc-400">{label}</span>
      {(Object.entries(labels) as [Key, string][]).map(([key, text]) => (
        <button key={key} type="button" aria-pressed={chosen === key} onClick={() => onChoose(key)}
          className={`px-2.5 py-1 text-xs rounded-lg transition-colors ${chosen === key ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}>
          {text}
        </button>
      ))}
    </div>
  );
}

const selectClassName = 'min-w-0 flex-1 px-2 py-1 bg-zinc-900 border border-zinc-800 rounded-lg text-xs text-zinc-200';

/** The options of Surprise me, collapsed until opened. Changes are remembered at once. */
export function SurpriseOptionsPanel({ options, onlyColors = false, onChange }: {
  options: SurpriseOptions;
  /** Leaves out the kind, the motion and the speed, for a design to paint on. */
  onlyColors?: boolean;
  onChange: (options: SurpriseOptions) => void;
}) {
  const [pickedColor, setPickedColor] = useState(() =>
    options.colors.choice === 'base_color' ? hexOf(options.colors.hue, options.colors.saturation) : '#ff8800');

  const change = (changed: Partial<SurpriseOptions>) => {
    const newOptions = { ...options, ...changed };
    localStorage.setItem(OPTIONS_KEY, JSON.stringify(newOptions));
    onChange(newOptions);
  };
  const colorKey = options.colors.choice === 'scheme' ? options.colors.scheme : options.colors.choice;
  const chooseColors = (key: string) => {
    if (key === 'any') change({ colors: { choice: 'any' } });
    else if (key === 'base_color') change({ colors: { choice: 'base_color', ...hueAndSaturation(pickedColor) } });
    else change({ colors: { choice: 'scheme', scheme: key as Scheme } });
  };
  const { colors, mood } = DEFAULT_SURPRISE_OPTIONS;
  const shownDefaults: Partial<SurpriseOptions> = onlyColors ? { colors, mood } : DEFAULT_SURPRISE_OPTIONS;
  const isDefault = JSON.stringify({ ...options, ...shownDefaults }) === JSON.stringify(options);

  return (
    <details className="rounded-lg bg-zinc-900/50 px-3 py-2">
      <summary className="text-xs text-zinc-400 cursor-pointer">{onlyColors ? 'Surprise options' : 'Advanced options'}{isDefault ? '' : ' (changed)'}</summary>
      <div className="mt-3 space-y-3">
        {!onlyColors && <Choices label="Kind" labels={KIND_LABELS} chosen={options.kind} onChoose={kind => change({ kind })} />}
        <Choices label="Colors" labels={MOOD_LABELS} chosen={options.mood} onChoose={mood => change({ mood })} />

        <div className="flex flex-wrap items-center gap-2">
          <label htmlFor="surprise-color-choice" className="w-full min-[400px]:w-20 text-xs text-zinc-400">Chosen by</label>
          <select id="surprise-color-choice" value={colorKey} onChange={event => chooseColors(event.target.value)} className={selectClassName}>
            {Object.entries(COLOR_LABELS).map(([key, text]) => <option key={key} value={key}>{text}</option>)}
          </select>
          {options.colors.choice === 'base_color' && (
            <input type="color" aria-label="The color to build the surprise around" value={pickedColor}
              onChange={event => {
                setPickedColor(event.target.value);
                change({ colors: { choice: 'base_color', ...hueAndSaturation(event.target.value) } });
              }}
              className="h-7 w-10 rounded bg-transparent" />
          )}
        </div>

        {!onlyColors && (
          <>
            <div className="flex flex-wrap items-center gap-2">
              <label htmlFor="surprise-motion" className="w-full min-[400px]:w-20 text-xs text-zinc-400">Motion</label>
              <select id="surprise-motion" value={options.motion ?? 'any'} onChange={event => change({ motion: event.target.value === 'any' ? null : event.target.value })}
                className={selectClassName}>
                <option value="any">Any calm motion</option>
                {Object.entries(MOTION_LABELS).map(([motion, text]) => <option key={motion} value={motion}>{text}</option>)}
              </select>
            </div>
            {options.motion && options.kind === 'any' && (
              <p className="text-xs text-zinc-500">An ever-changing scene has no motion of the strip, so a chosen motion leaves those scenes out.</p>
            )}

            <fieldset className="flex flex-wrap items-center gap-x-3 gap-y-2">
              <legend className="sr-only">Speed range</legend>
              <span aria-hidden="true" className="w-full min-[400px]:w-20 text-xs text-zinc-400">Speed</span>
              {(['slowest', 'fastest'] as const).map(end => (
                <label key={end} className="flex flex-1 min-w-[120px] items-center gap-2 text-xs text-zinc-400">
                  {end === 'slowest' ? 'From' : 'To'}
                  <input type="range" min="1" max="10" value={options[end]} className="flex-1"
                    onChange={event => {
                      const value = Number(event.target.value);
                      // Keeps the range the right way round
                      if (end === 'slowest') change({ slowest: value, fastest: Math.max(value, options.fastest) });
                      else change({ fastest: value, slowest: Math.min(value, options.slowest) });
                    }} />
                  <span className="w-5 text-violet-400 font-medium">{options[end]}</span>
                </label>
              ))}
            </fieldset>
            <p className="text-xs text-zinc-500">The speed is for motions the strip runs. Ever-changing scenes are always calm.</p>
          </>
        )}

        <button type="button" disabled={isDefault} onClick={() => change(shownDefaults)}
          className="px-3 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-50">
          Back to the defaults
        </button>
      </div>
    </details>
  );
}
