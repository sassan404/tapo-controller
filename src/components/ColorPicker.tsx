import { HsvColorPicker } from 'react-colorful';
import type { ColorChoices } from '../useColorChoices';

const QUICK_COLORS = [
  { name: 'Red', hue: 0, saturation: 100, background: '#ef4444' },
  { name: 'Orange', hue: 25, saturation: 100, background: '#f97316' },
  { name: 'Yellow', hue: 45, saturation: 100, background: '#eab308' },
  { name: 'Green', hue: 120, saturation: 80, background: '#22c55e' },
  { name: 'Cyan', hue: 180, saturation: 80, background: '#06b6d4' },
  { name: 'Blue', hue: 220, saturation: 90, background: '#3b82f6' },
  { name: 'Purple', hue: 270, saturation: 80, background: '#a855f7' },
  { name: 'Pink', hue: 320, saturation: 80, background: '#ec4899' },
];

/** Picks the color of the strip, or of the brush while painting. */
export function ColorPicker({ choices }: { choices: ColorChoices }) {
  return (
    <>
      <div className="bg-zinc-900/50 rounded-xl p-4">
        {/* Pressing the color that is already picked does not call onChange */}
        <HsvColorPicker color={choices.color} onChange={choices.changeColor} onPointerDown={choices.chooseLitBrush} />
      </div>
      <div className="grid grid-cols-8 gap-2">
        {QUICK_COLORS.map(({ name, hue, saturation, background }) => (
          <button key={name} type="button" aria-label={name} title={name} onClick={() => choices.applyQuickColor(hue, saturation)}
            className="aspect-square md:aspect-auto md:h-10 rounded-lg hover:scale-105 transition-transform"
            style={{ backgroundColor: background }} />
        ))}
      </div>
    </>
  );
}
