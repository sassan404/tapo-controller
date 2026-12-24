import { useEffect, useRef, useState } from 'react';
import { HsvColorPicker } from 'react-colorful';
import { ChevronLeft, ChevronRight, Minus, Plus, Undo2 } from 'lucide-react';
import type { SegmentColor } from '../segmentAnimation';
import {
  hsvToPaletteColor, MAXIMUM_PALETTE_COLORS, paletteColorToHsv, paletteSwatchStyle, withMoved,
} from './paletteColors';

const smallButton = 'flex items-center gap-1 px-2.5 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40 disabled:cursor-not-allowed';
const WHITES = [
  { label: 'Warm white', color_temp: 2700 },
  { label: 'White', color_temp: 4000 },
  { label: 'Cool white', color_temp: 6500 },
];
/** Changes of a drag that follow each other this closely are undone together. */
const SAME_DRAG_MILLISECONDS = 600;
const MOST_UNDO_STEPS = 50;
/** The picker cannot show how warm a white is, so a white this pale stays the same white. */
const PALEST_SATURATION = 3;

/** Picks the colors of a palette one by one from the full color spectrum. */
export function ColorPaletteEditor({ colors, onChange }: {
  colors: SegmentColor[];
  onChange: (colors: SegmentColor[]) => void;
}) {
  const [selected, setSelected] = useState(0);
  const currentIndex = Math.min(selected, Math.max(0, colors.length - 1));
  const current = colors[currentIndex] ?? { hue: 0, saturation: 100, brightness: 100 };
  /** The palettes before each change made here, the newest last. */
  const undo = useRef({ steps: [] as SegmentColor[][], newest: JSON.stringify(colors), draggedAt: 0 });
  // Colors from elsewhere are not a change to go back over
  if (undo.current.newest !== JSON.stringify(colors)) {
    undo.current = { steps: [], newest: JSON.stringify(colors), draggedAt: 0 };
  }

  useEffect(() => {
    if (selected >= colors.length) setSelected(Math.max(0, colors.length - 1));
  }, [colors.length, selected]);

  const change = (changed: SegmentColor[], isDrag = false) => {
    const { steps, newest, draggedAt } = undo.current;
    const text = JSON.stringify(changed);
    if (text === newest) return;
    const now = Date.now();
    const isSameDrag = isDrag && now - draggedAt < SAME_DRAG_MILLISECONDS;
    undo.current = {
      steps: isSameDrag ? steps : [...steps, colors].slice(-MOST_UNDO_STEPS),
      newest: text,
      draggedAt: isDrag ? now : 0,
    };
    onChange(changed);
  };

  const undoLast = () => {
    const { steps } = undo.current;
    const before = steps[steps.length - 1];
    if (!before) return;
    undo.current = { steps: steps.slice(0, -1), newest: JSON.stringify(before), draggedAt: 0 };
    onChange(before);
  };

  const select = (index: number) => {
    undo.current.draggedAt = 0;
    setSelected(index);
  };

  const setCurrent = (color: SegmentColor, isDrag = false) => {
    change(colors.map((other, index) => (index === currentIndex ? color : other)), isDrag);
  };

  const pick = (hsv: Parameters<typeof hsvToPaletteColor>[0]) => {
    const picked = hsvToPaletteColor(hsv);
    const staysWhite = 'color_temp' in current && hsv.s <= PALEST_SATURATION;
    setCurrent(staysWhite ? { ...current, brightness: picked.brightness } : picked, true);
  };

  const addColor = () => {
    if (colors.length >= MAXIMUM_PALETTE_COLORS) return;
    const hsv = paletteColorToHsv(current);
    const added = hsvToPaletteColor({ h: (hsv.h + 60) % 360, s: 100, v: 100 });
    change([...colors, added]);
    setSelected(colors.length);
  };

  const removeColor = () => {
    if (colors.length <= 1) return;
    change(colors.filter((_, index) => index !== currentIndex));
    setSelected(Math.min(currentIndex, colors.length - 2));
  };

  const moveColor = (direction: -1 | 1) => {
    change(withMoved(colors, currentIndex, direction));
    setSelected(currentIndex + direction);
  };

  return (
    <div className="space-y-2">
      <div role="group" aria-label="Palette colors" className="flex flex-wrap items-center gap-1.5">
        {colors.map((color, index) => {
          const isSelected = index === currentIndex;
          return (
            <button key={index} type="button" aria-label={`Color ${index + 1}`} aria-pressed={isSelected}
              onClick={() => select(index)}
              className={`w-8 h-8 rounded-md transition-transform ${isSelected ? 'ring-2 ring-white scale-105' : 'ring-1 ring-zinc-700 hover:ring-zinc-500'}`}
              style={paletteSwatchStyle(color)} />
          );
        })}
      </div>
      <div className="flex flex-wrap gap-1.5">
        <button type="button" onClick={addColor} disabled={colors.length >= MAXIMUM_PALETTE_COLORS} className={smallButton}>
          <Plus size={12} /> Add color
        </button>
        <button type="button" onClick={removeColor} disabled={colors.length <= 1} className={smallButton}>
          <Minus size={12} /> Remove color
        </button>
        <button type="button" aria-label="Move the color earlier" title="Move the color earlier" onClick={() => moveColor(-1)}
          disabled={currentIndex === 0} className={smallButton}>
          <ChevronLeft size={14} />
        </button>
        <button type="button" aria-label="Move the color later" title="Move the color later" onClick={() => moveColor(1)}
          disabled={currentIndex >= colors.length - 1} className={smallButton}>
          <ChevronRight size={14} />
        </button>
        <button type="button" onClick={undoLast} disabled={undo.current.steps.length === 0} className={smallButton}>
          <Undo2 size={12} /> Undo
        </button>
        {colors.length >= MAXIMUM_PALETTE_COLORS && (
          <span className="self-center text-xs text-zinc-500">Up to {MAXIMUM_PALETTE_COLORS} colors.</span>
        )}
      </div>
      <div className="max-w-[240px] bg-zinc-900/50 rounded-xl p-3">
        <HsvColorPicker color={paletteColorToHsv(current)} onChange={pick} />
      </div>
      <div role="group" aria-label="Whites" className="flex flex-wrap gap-1.5">
        {WHITES.map(({ label, color_temp }) => (
          <button key={label} type="button" aria-pressed={'color_temp' in current && current.color_temp === color_temp}
            onClick={() => setCurrent({ color_temp, brightness: current.brightness || 100 })}
            className={`${smallButton} aria-pressed:ring-1 aria-pressed:ring-violet-500`}>
            <span aria-hidden="true" className="w-3 h-3 rounded-full" style={paletteSwatchStyle({ color_temp, brightness: 100 })} />
            {label}
          </button>
        ))}
      </div>
    </div>
  );
}
