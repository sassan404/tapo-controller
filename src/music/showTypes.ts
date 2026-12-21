/** Hue, saturation, brightness and 0, as the strip takes it. */
export type ShowColor = [number, number, number, number];

export interface StripPart {
  /** From 0 (the start of the strip) to 1 (its end). */
  start: number;
  end: number;
}

export type ShowAction = 'on' | 'off' | 'flash' | 'fade' | 'blend';

export interface Moment {
  seconds: number;
  part: StripPart;
  action: ShowAction;
  color: ShowColor;
  /** 0 to 2, where 1 is normal. */
  strength: number;
  priority: number;
}

export interface Show {
  title: string;
  length_seconds: number;
  colors: ShowColor[];
  beats: number[];
  moments: Moment[];
}

export const ACTION_LABELS: Record<ShowAction, string> = {
  on: 'On', off: 'Off', flash: 'Flash', fade: 'Fade', blend: 'Blend',
};

export const PART_PRESETS: { label: string; part: StripPart }[] = [
  { label: 'Whole strip', part: { start: 0, end: 1 } },
  { label: 'First half', part: { start: 0, end: 0.5 } },
  { label: 'Second half', part: { start: 0.5, end: 1 } },
  ...[1, 2, 3, 4, 5].map(number => ({ label: `Fifth ${number}`, part: { start: (number - 1) / 5, end: number / 5 } })),
];

export const WHITE: ShowColor = [0, 0, 100, 0];

export function partLabel(part: StripPart) {
  const preset = PART_PRESETS.find(({ part: presetPart }) =>
    Math.abs(presetPart.start - part.start) < 0.001 && Math.abs(presetPart.end - part.end) < 0.001);
  return preset?.label ?? `${Math.round(part.start * 100)}% to ${Math.round(part.end * 100)}%`;
}

export function colorStyle([hue, saturation, brightness]: ShowColor) {
  return { backgroundColor: `hsl(${hue}, ${saturation}%, ${Math.max(15, brightness / 2)}%)` };
}

export function clock(seconds: number, withHundredths = false) {
  const whole = Math.max(0, seconds);
  const minutes = Math.floor(whole / 60);
  const rest = whole - minutes * 60;
  return withHundredths
    ? `${minutes}:${rest.toFixed(2).padStart(5, '0')}`
    : `${minutes}:${String(Math.floor(rest)).padStart(2, '0')}`;
}

/** The beat nearest to a moment, or the moment itself without beats. */
export function nearestBeat(beats: number[], seconds: number) {
  if (beats.length === 0) return seconds;
  let low = 0;
  let high = beats.length - 1;
  while (low < high) {
    const middle = Math.floor((low + high) / 2);
    if (beats[middle] < seconds) low = middle + 1;
    else high = middle;
  }
  const before = beats[Math.max(0, low - 1)];
  const after = beats[low];
  return Math.abs(before - seconds) <= Math.abs(after - seconds) ? before : after;
}

/** The beat before or after this moment, or a small step without beats. */
export function neighborBeat(beats: number[], seconds: number, direction: 1 | -1) {
  const neighbor = direction > 0 ? beats.find(beat => beat > seconds + 0.001) : [...beats].reverse().find(beat => beat < seconds - 0.001);
  return neighbor ?? seconds + direction * 0.05;
}

export interface ShowSummary {
  title: string;
  file_name: string;
  /** Where the lights come from, such as a map's difficulty. */
  origin: string;
  length_seconds: number;
  moment_count: number;
  colors: { hue: number; saturation: number; brightness: number }[];
  /** Set for an automatic show. */
  variation: number | null;
}
