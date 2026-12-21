import { HsvColorPicker } from 'react-colorful';
import { Thermometer } from 'lucide-react';
import { segmentStyle } from '../segmentStyle';
import type { StripReading } from '../stripReading';
import type { EditChoices } from '../useEditChoices';
import { PaintStrip } from './PaintStrip';

const MODE_LABELS = { color: 'Color', white: 'White', segments: 'Segments' };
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

/** Gives the strip one color or white, or paints its segments. */
export function EditTab({ reading, choices }: { reading: StripReading; choices: EditChoices }) {
  const { mode, brush, color, colorTemp } = choices;
  const brushIsOff = brush.brightness === 0;
  return (
    <>
      <div className="flex gap-1 p-1 bg-zinc-900/50 rounded-lg">
        {(Object.keys(MODE_LABELS) as (keyof typeof MODE_LABELS)[]).map(choice => (
          <button key={choice} type="button" aria-pressed={mode === choice} onClick={() => choices.changeMode(choice)}
            className={`flex-1 py-2 rounded-md text-sm font-medium transition-colors ${mode !== choice ? 'text-zinc-400 hover:text-zinc-200' : choice === 'white' ? 'bg-amber-500 text-white' : 'bg-violet-600 text-white'}`}>
            {MODE_LABELS[choice]}
          </button>
        ))}
      </div>

      {mode === 'segments' && (
        <>
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <div className="w-8 h-8 rounded-lg bg-zinc-800 border border-zinc-700 overflow-hidden">
                <div className="h-full" style={segmentStyle(brush, 1)} />
              </div>
              <span className="text-sm text-zinc-400">Brush: {brushIsOff ? 'Off' : `${brush.brightness}%`}</span>
            </div>
            <button type="button" onClick={choices.chooseOffBrush} aria-pressed={brushIsOff}
              className={`px-4 py-2 rounded-lg text-sm font-medium transition-colors ${brushIsOff ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-400 hover:bg-zinc-700'}`}>
              Off
            </button>
          </div>
          <PaintStrip reading={reading} brush={brush} />
        </>
      )}

      {mode !== 'white' ? (
        <>
          <div className="bg-zinc-900/50 rounded-xl p-4">
            {/* Pressing the color that is already picked does not call onChange */}
            <HsvColorPicker color={color} onChange={choices.changeColor} onPointerDown={choices.chooseLitBrush} />
          </div>
          <div className="grid grid-cols-8 gap-2">
            {QUICK_COLORS.map(({ name, hue, saturation, background }) => (
              <button key={name} type="button" aria-label={name} title={name} onClick={() => choices.applyQuickColor(hue, saturation)}
                className="aspect-square md:aspect-auto md:h-10 rounded-lg hover:scale-105 transition-transform"
                style={{ backgroundColor: background }} />
            ))}
          </div>
        </>
      ) : (
        <label className="block bg-zinc-900/50 rounded-xl p-4">
          <span className="flex items-center justify-between mb-3">
            <span className="flex items-center gap-2">
              <Thermometer size={14} className="text-orange-400" />
              <span className="text-sm text-zinc-400">Temperature</span>
            </span>
            <span className="text-base font-medium text-orange-400">{colorTemp}K</span>
          </span>
          <input type="range" min="2500" max="6500" value={colorTemp}
            onChange={event => choices.changeColorTemp(Number(event.target.value))}
            className="w-full temp-slider" />
          <span aria-hidden="true" className="flex justify-between mt-2 text-xs text-zinc-600">
            <span>Warm</span>
            <span>Cool</span>
          </span>
        </label>
      )}
    </>
  );
}
