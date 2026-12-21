import { Thermometer } from 'lucide-react';
import type { ColorChoices } from '../useColorChoices';
import { ColorPicker } from './ColorPicker';

/** Gives the whole strip one color or white. */
export function ColorTab({ choices }: { choices: ColorChoices }) {
  return (
    <>
      <ColorPicker choices={choices} />
      <label className="block bg-zinc-900/50 rounded-xl p-4">
        <span className="flex items-center justify-between mb-3">
          <span className="flex items-center gap-2">
            <Thermometer aria-hidden="true" size={14} className="text-orange-400" />
            <span className="text-sm text-zinc-400">White</span>
          </span>
          <span className="text-base font-medium text-orange-400">{choices.colorTemp} K</span>
        </span>
        <input type="range" min="2500" max="6500" value={choices.colorTemp}
          onChange={event => choices.changeColorTemp(Number(event.target.value))}
          className="w-full temp-slider" />
        <span aria-hidden="true" className="flex justify-between mt-2 text-xs text-zinc-600">
          <span>Warm</span>
          <span>Cool</span>
        </span>
      </label>
    </>
  );
}
