import { useState } from 'react';
import { invoke } from '../invoke';
import { segmentStyle } from '../segmentStyle';
import type { Brush } from '../stripChanges';
import type { StripReading } from '../stripReading';
import type { ColorChoices } from '../useColorChoices';
import { ColorPicker } from './ColorPicker';
import { PaintStrip } from './PaintStrip';
import { loadSurpriseOptions, SurpriseOptionsPanel } from './SurpriseOptionsPanel';
import { ViewLogsLink } from './ViewLogsLink';

/** Paints the segments with the picked color, and moves the design. */
export function PaintTab({ reading, choices }: { reading: StripReading; choices: ColorChoices }) {
  const { brush } = choices;
  const brushIsOff = brush.brightness === 0;
  const [surpriseOptions, setSurpriseOptions] = useState(loadSurpriseOptions);
  const [surpriseError, setSurpriseError] = useState('');

  /** Paints it like one stroke, so that Undo takes it back and a motion keeps running. */
  const paintSurprise = async (segmentCount: number) => {
    setSurpriseError('');
    try {
      const colors = await invoke<Brush[]>('surprise_design', { segmentCount, surprise: surpriseOptions });
      reading.changes.paintColors(new Map(colors.map((color, position) => [position, color])));
    } catch (error) {
      setSurpriseError(String(error));
    }
  };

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
      <PaintStrip reading={reading} brush={brush} onSurprise={paintSurprise} />
      {surpriseError && <p role="alert" className="text-xs text-red-400 break-words">{surpriseError} <ViewLogsLink /></p>}
      <SurpriseOptionsPanel options={surpriseOptions} onlyColors onChange={setSurpriseOptions} />
      <ColorPicker choices={choices} />
    </>
  );
}
