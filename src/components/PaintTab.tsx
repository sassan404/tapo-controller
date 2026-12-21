import { segmentStyle } from '../segmentStyle';
import type { StripReading } from '../stripReading';
import type { ColorChoices } from '../useColorChoices';
import { ColorPicker } from './ColorPicker';
import { PaintStrip } from './PaintStrip';

/** Paints the segments with the picked color, and moves the design. */
export function PaintTab({ reading, choices }: { reading: StripReading; choices: ColorChoices }) {
  const { brush } = choices;
  const brushIsOff = brush.brightness === 0;
  return (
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
      <ColorPicker choices={choices} />
    </>
  );
}
