import { useState } from 'react';
import { Copy, Plus, Trash2 } from 'lucide-react';
import { ColorPaletteEditor } from './ColorPaletteEditor';
import {
  chosenCombination, CombinationChoice, combinationName, LONGEST_COMBINATION_NAME, MAXIMUM_COMBINATIONS,
  withChanged, withDuplicate, withNewCombination, withoutChosen,
} from './colorCombinations';
import { paletteSwatchStyle } from './paletteColors';

const smallButton = 'flex items-center gap-1 px-2.5 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40 disabled:cursor-not-allowed';

/** The color combinations. The chosen one plays and can be edited. */
export function CombinationPicker({ choice, onChange }: {
  choice: CombinationChoice;
  onChange: (choice: CombinationChoice) => void;
}) {
  const [removingId, setRemovingId] = useState('');
  const chosen = chosenCombination(choice);
  const isFull = choice.combinations.length >= MAXIMUM_COMBINATIONS;

  return (
    <div className="space-y-3">
      <div role="group" aria-label="Color combinations" className="flex flex-wrap gap-1.5">
        {choice.combinations.map(combination => {
          const isChosen = combination.id === chosen.id;
          return (
            <button key={combination.id} type="button" aria-pressed={isChosen}
              onClick={() => onChange({ ...choice, combination_id: combination.id })}
              className={`max-w-full px-2.5 py-2 space-y-1.5 text-left rounded-lg bg-zinc-800 transition-colors ${isChosen ? 'ring-2 ring-violet-500 text-white' : 'text-zinc-300 hover:bg-zinc-700'}`}>
              <span className="block max-w-36 truncate text-xs">{combinationName(combination)}</span>
              <span aria-hidden="true" className="flex h-3 min-w-20 rounded overflow-hidden">
                {combination.colors.map((color, index) => <span key={index} className="flex-1" style={paletteSwatchStyle(color)} />)}
              </span>
            </button>
          );
        })}
        <button type="button" disabled={isFull} onClick={() => onChange(withNewCombination(choice))} className={smallButton}>
          <Plus size={12} /> New
        </button>
      </div>
      {isFull && <p className="text-xs text-zinc-500">Up to {MAXIMUM_COMBINATIONS} combinations.</p>}

      <div className="rounded-lg bg-zinc-950/40 p-3 space-y-3">
        <div className="flex flex-wrap items-center gap-1.5">
          <input type="text" aria-label="Name of the combination" value={chosen.name} maxLength={LONGEST_COMBINATION_NAME} placeholder="Unnamed"
            onChange={event => onChange(withChanged(choice, { name: event.target.value }))}
            className="flex-1 min-w-32 px-2.5 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-200 placeholder:text-zinc-500" />
          <button type="button" disabled={isFull} onClick={() => onChange(withDuplicate(choice))} className={smallButton}>
            <Copy size={12} /> Duplicate
          </button>
          {choice.combinations.length > 1 && removingId !== chosen.id && (
            <button type="button" onClick={() => setRemovingId(chosen.id)} className={smallButton}>
              <Trash2 size={12} /> Delete
            </button>
          )}
        </div>
        {choice.combinations.length > 1 && removingId === chosen.id && (
          <div role="group" aria-label="Delete the combination" className="flex flex-wrap items-center gap-1.5 text-xs text-zinc-300">
            <span className="min-w-0 break-words">Delete "{combinationName(chosen)}"?</span>
            <button type="button" autoFocus onClick={() => setRemovingId('')} className={smallButton}>Keep</button>
            <button type="button" onClick={() => { setRemovingId(''); onChange(withoutChosen(choice)); }}
              className="px-2.5 py-1.5 text-xs rounded-lg bg-red-600 text-white hover:bg-red-500">Delete</button>
          </div>
        )}
        <ColorPaletteEditor key={chosen.id} colors={chosen.colors} onChange={colors => onChange(withChanged(choice, { colors }))} />
      </div>
    </div>
  );
}
