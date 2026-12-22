import { KeyboardEvent as ReactKeyboardEvent, PointerEvent as ReactPointerEvent, useEffect, useRef, useState } from 'react';
import { invoke } from '../invoke';
import type { SegmentColor } from '../segmentAnimation';
import { MAXIMUM_PALETTE_COLORS, paletteSwatchStyle } from './paletteColors';

const COLOR_KEYS = ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k'];
const PART_COUNT = 5;
/** Keeps the parts apart from the colors. */
const FIRST_PART_ID = 101;

/** Sliders and buttons do not use letters or numbers, so the keys keep working after one was used. */
function takesText(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return false;
  if (target instanceof HTMLInputElement) return !['range', 'checkbox', 'radio', 'button'].includes(target.type);
  return target.isContentEditable || target instanceof HTMLSelectElement || target instanceof HTMLTextAreaElement;
}

/** The pad of a key, or null. The number row is read by place, as some keyboards need Shift for it. */
function padOfKey({ key, code }: KeyboardEvent, colorCount: number) {
  const color = COLOR_KEYS.indexOf(key.toLowerCase());
  if (color >= 0) return color < colorCount ? color + 1 : null;
  const part = /^(?:Digit|Numpad)([1-5])$/.exec(code);
  return part ? FIRST_PART_ID + Number(part[1]) - 1 : null;
}

/** Plays the lights with the keyboard or with pads: colors on the whole strip, and parts of it. */
export function Instrument({ ip, colors, isActive, note }: {
  ip: string;
  colors: SegmentColor[];
  /** Whether lights run that can be played. */
  isActive: boolean;
  note: string;
}) {
  const pads = colors.filter(color => color.brightness > 0).slice(0, MAXIMUM_PALETTE_COLORS);
  const [held, setHeld] = useState<number[]>([]);
  const [selected, setSelected] = useState(0);
  const [error, setError] = useState('');
  /** One after another, so that no release overtakes its press. */
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const heldPads = useRef(new Set<number>());
  const padOfHeldKey = useRef(new Map<string, number>());
  /** Known at once, for a number that is pressed right after a letter. */
  const newestSelected = useRef(0);
  const lastPad = Math.max(0, pads.length - 1);
  const selectedColor = Math.min(selected, lastPad);

  const send = (command: 'press_light' | 'release_light', req: Record<string, unknown>) => {
    queue.current = queue.current
      .then(() => invoke(command, { req: { ip, ...req } }))
      .then(() => setError(''), sendError => setError(String(sendError)));
  };
  const press = (id: number) => {
    if (!isActive || heldPads.current.has(id)) return;
    const isPart = id >= FIRST_PART_ID;
    const color = pads[isPart ? Math.min(newestSelected.current, lastPad) : id - 1];
    if (!color) return;
    if (!isPart) {
      newestSelected.current = id - 1;
      setSelected(id - 1);
    }
    heldPads.current.add(id);
    setHeld([...heldPads.current]);
    const part = id - FIRST_PART_ID;
    send('press_light', { id, color, from: isPart ? part / PART_COUNT : 0, to: isPart ? (part + 1) / PART_COUNT : 1 });
  };
  const release = (id: number) => {
    if (!heldPads.current.delete(id)) return;
    setHeld([...heldPads.current]);
    send('release_light', { id });
  };
  const releaseAll = () => {
    padOfHeldKey.current.clear();
    [...heldPads.current].forEach(release);
  };

  const newest = useRef({ press, release, releaseAll, colorCount: pads.length });
  newest.current = { press, release, releaseAll, colorCount: pads.length };

  useEffect(() => {
    if (!isActive) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.altKey || event.metaKey || takesText(event.target)) return;
      const pad = padOfKey(event, newest.current.colorCount);
      if (pad === null) return;
      event.preventDefault();
      if (event.repeat) return;
      padOfHeldKey.current.set(event.code, pad);
      newest.current.press(pad);
    };
    const onKeyUp = (event: KeyboardEvent) => {
      const pad = padOfHeldKey.current.get(event.code);
      if (pad === undefined) return;
      padOfHeldKey.current.delete(event.code);
      newest.current.release(pad);
    };
    // Another window gets the release of a key that is held meanwhile
    const onBlur = () => newest.current.releaseAll();
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', onBlur);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', onBlur);
      newest.current.releaseAll();
    };
  }, [isActive]);

  const padEvents = (id: number) => ({
    onPointerDown: (event: ReactPointerEvent<HTMLButtonElement>) => {
      if (event.button !== 0) return;
      // The release counts wherever the pointer is by then
      event.currentTarget.setPointerCapture(event.pointerId);
      press(id);
    },
    onPointerUp: () => release(id),
    onPointerCancel: () => release(id),
    onLostPointerCapture: () => release(id),
    onKeyDown: (event: ReactKeyboardEvent) => {
      if (event.key !== ' ' && event.key !== 'Enter') return;
      event.preventDefault();
      if (!event.repeat) press(id);
    },
    onKeyUp: (event: ReactKeyboardEvent) => { if (event.key === ' ' || event.key === 'Enter') release(id); },
    onBlur: () => release(id),
  });
  const padClassName = (id: number) => `h-12 flex-1 min-w-[44px] touch-none select-none rounded-lg text-sm font-semibold transition-transform disabled:cursor-not-allowed disabled:opacity-40 ${held.includes(id) ? 'scale-95 ring-2 ring-white' : 'ring-1 ring-zinc-700 enabled:hover:ring-zinc-500'}`;

  return (
    <div className="space-y-2">
      <div role="group" aria-label="Play a color" className="flex flex-wrap gap-1.5">
        {pads.map((color, index) => (
          <button key={index} type="button" disabled={!isActive} aria-label={`Play color ${index + 1}, key ${COLOR_KEYS[index].toUpperCase()}`}
            className={`${padClassName(index + 1)} text-white [text-shadow:0_1px_3px_#000]`} style={paletteSwatchStyle(color)} {...padEvents(index + 1)}>
            {COLOR_KEYS[index].toUpperCase()}
          </button>
        ))}
      </div>
      <div role="group" aria-label="Play a part of the strip" className="flex gap-1.5">
        {Array.from({ length: PART_COUNT }, (_, part) => (
          <button key={part} type="button" disabled={!isActive} aria-label={`Play part ${part + 1} of the strip`}
            className={`${padClassName(FIRST_PART_ID + part)} bg-zinc-800 text-zinc-300`}
            style={pads[selectedColor] && { boxShadow: `inset 0 -4px 0 ${paletteSwatchStyle(pads[selectedColor]).backgroundColor}` }}
            {...padEvents(FIRST_PART_ID + part)}>
            {part + 1}
          </button>
        ))}
      </div>
      <p className="text-xs text-zinc-500">
        {isActive ? note : 'Press Start to play them.'} Letters play a color, numbers play a part of the strip in the last color.
      </p>
      {error && <p role="alert" className="text-xs text-red-400 break-words">{error}</p>}
    </div>
  );
}
