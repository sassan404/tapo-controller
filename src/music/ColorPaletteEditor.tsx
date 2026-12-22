import { useEffect, useState } from 'react';
import { HsvColorPicker } from 'react-colorful';
import { Minus, Plus } from 'lucide-react';
import type { SegmentColor } from '../segmentAnimation';
import {
  hsvToPaletteColor, MAXIMUM_PALETTE_COLORS, paletteColorToHsv, paletteSwatchStyle,
} from './paletteColors';

const smallButton = 'flex items-center gap-1 px-2.5 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40 disabled:cursor-not-allowed';

/** Picks the colors of a palette one by one from the full color spectrum. */
export function ColorPaletteEditor({ colors, onChange }: {
  colors: SegmentColor[];
  onChange: (colors: SegmentColor[]) => void;
}) {
  const [selected, setSelected] = useState(0);
  const currentIndex = Math.min(selected, Math.max(0, colors.length - 1));
  const current = colors[currentIndex] ?? { hue: 0, saturation: 100, brightness: 100 };

  useEffect(() => {
    if (selected >= colors.length) setSelected(Math.max(0, colors.length - 1));
  }, [colors.length, selected]);

  const changeColor = (hsv: Parameters<typeof hsvToPaletteColor>[0]) => {
    onChange(colors.map((color, index) => (index === currentIndex ? hsvToPaletteColor(hsv) : color)));
  };

  const addColor = () => {
    if (colors.length >= MAXIMUM_PALETTE_COLORS) return;
    const hsv = paletteColorToHsv(current);
    const added = hsvToPaletteColor({ h: (hsv.h + 60) % 360, s: 100, v: 100 });
    onChange([...colors, added]);
    setSelected(colors.length);
  };

  const removeColor = () => {
    if (colors.length <= 1) return;
    onChange(colors.filter((_, index) => index !== currentIndex));
    setSelected(Math.min(currentIndex, colors.length - 2));
  };

  return (
    <div className="space-y-2">
      <div role="group" aria-label="Palette colors" className="flex flex-wrap items-center gap-1.5">
        {colors.map((color, index) => {
          const isSelected = index === currentIndex;
          return (
            <button key={index} type="button" aria-label={`Color ${index + 1}`} aria-pressed={isSelected}
              onClick={() => setSelected(index)}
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
        {colors.length >= MAXIMUM_PALETTE_COLORS && (
          <span className="self-center text-xs text-zinc-500">Up to {MAXIMUM_PALETTE_COLORS} colors.</span>
        )}
      </div>
      <div className="max-w-[240px] bg-zinc-900/50 rounded-xl p-3">
        <HsvColorPicker color={paletteColorToHsv(current)} onChange={changeColor} />
      </div>
    </div>
  );
}
