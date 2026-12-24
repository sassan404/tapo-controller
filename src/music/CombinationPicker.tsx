import { useRef, useState } from 'react';
import { ChevronLeft, ChevronRight, Copy, Pin, Plus, Trash2 } from 'lucide-react';
import type { SegmentColor } from '../segmentAnimation';
import { ColorPaletteEditor } from './ColorPaletteEditor';
import {
  canRemoveChosen, chosenCombination, CombinationChoice, combinationName, isFull, keptCombinations, LONGEST_COMBINATION_NAME,
  MAXIMUM_COMBINATIONS, withChanged, withChosenMoved, withCopiedColors, withDuplicate, withKept, withNewCombination, withoutChosen,
} from './colorCombinations';
import { ColorSet, CUSTOM_COLORS, RANDOM_COLORS, RANDOM_SET } from './colorSets';
import { Choice } from './MusicStyleSettings';
import { distinctLitColors, paletteSwatchStyle } from './paletteColors';
import { PresetSelect } from './PresetSelect';

const smallButton = 'flex items-center gap-1 px-2.5 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40 disabled:cursor-not-allowed';

/** The colors, or the name of ready-made ones that are not known yet. */
function ColorBar({ colors, name }: { colors: SegmentColor[]; name?: string }) {
  if (colors.length === 0) return <span className="block h-3 max-w-36 truncate text-[10px] leading-3 text-zinc-400">{name}</span>;
  return (
    <span aria-hidden="true" className="flex h-3 min-w-20 rounded overflow-hidden">
      {colors.map((color, index) => <span key={index} className="flex-1" style={paletteSwatchStyle(color)} />)}
    </span>
  );
}

/** The color combinations. The chosen one plays and can be edited. */
export function CombinationPicker({ choice, colorSets, playingColors, musicPlays, onChange, onNewRandom }: {
  choice: CombinationChoice;
  /** The ready-made colors besides Random, empty until they have been listed. */
  colorSets: ColorSet[];
  /** What the music plays with now, for colors that only the app knows. Empty without music. */
  playingColors: SegmentColor[];
  musicPlays: boolean;
  onChange: (choice: CombinationChoice) => void;
  onNewRandom: () => void;
}) {
  const [removingId, setRemovingId] = useState('');
  const chosen = chosenCombination(choice);
  const kept = keptCombinations(choice);
  const full = isFull(choice);
  const place = kept.indexOf(chosen);
  const readyMade = [RANDOM_SET, ...colorSets];
  const isReadyMade = chosen.source !== CUSTOM_COLORS;
  const chosenSet = readyMade.find(({ key }) => key === chosen.source);
  /** The colors to copy from ready-made ones, empty while they are unknown. */
  const readyMadeColors = !isReadyMade ? [] : distinctLitColors(chosenSet && chosenSet.colors.length > 0 ? chosenSet.colors : playingColors);
  const isRandom = chosen.source === RANDOM_COLORS;
  /** By combination, so that Ready-made comes back to it after a look at My colors. */
  const lastReadyMade = useRef<Record<string, string>>({});
  const setSource = (source: string) => {
    if (isReadyMade) lastReadyMade.current[chosen.id] = chosen.source;
    onChange(withChanged(choice, { source }));
  };

  return (
    <div className="space-y-3">
      <div role="group" aria-label="Color combinations" className="flex flex-wrap gap-1.5">
        {choice.combinations.map(combination => {
          const isChosen = combination.id === chosen.id;
          const set = readyMade.find(({ key }) => key === combination.source);
          const known = combination.source === CUSTOM_COLORS ? combination.colors : set?.colors ?? [];
          return (
            <button key={combination.id} type="button" aria-pressed={isChosen}
              onClick={() => onChange({ ...choice, combination_id: combination.id })}
              className={`max-w-full px-2.5 py-2 space-y-1.5 text-left rounded-lg bg-zinc-800 transition-colors ${combination.is_temporary ? 'outline-dashed outline-1 outline-offset-2 outline-zinc-500' : ''} ${isChosen ? 'ring-2 ring-violet-500 text-white' : 'text-zinc-300 hover:bg-zinc-700'}`}>
              <span className="block max-w-36 truncate text-xs">{combinationName(combination)}{combination.is_temporary && ' (temporary)'}</span>
              <ColorBar colors={known.length === 0 && isChosen ? playingColors : known} name={set?.name} />
            </button>
          );
        })}
        <button type="button" disabled={full} onClick={() => onChange(withNewCombination(choice))} className={smallButton}>
          <Plus size={12} /> New
        </button>
      </div>
      {full && <p className="text-xs text-zinc-500">Up to {MAXIMUM_COMBINATIONS} combinations. Delete one to add another.</p>}

      <div className="rounded-lg bg-zinc-950/40 p-3 space-y-3">
        {chosen.is_temporary && (
          <div className="flex flex-wrap items-center gap-2">
            <button type="button" disabled={full} onClick={() => onChange(withKept(choice))}
              className="flex items-center gap-1 px-2.5 py-1.5 text-xs rounded-lg bg-violet-600 text-white enabled:hover:bg-violet-500 disabled:opacity-40 disabled:cursor-not-allowed">
              <Pin size={12} /> Keep
            </button>
            <p className="flex-1 min-w-40 text-xs text-zinc-400">
              Temporary: the next look, scene or surprise takes its place, with any changes you make here, unless you keep it.
            </p>
          </div>
        )}
        <div className="flex flex-wrap items-center gap-1.5">
          <input type="text" aria-label="Name of the combination" value={chosen.name} maxLength={LONGEST_COMBINATION_NAME} placeholder="Unnamed"
            onChange={event => onChange(withChanged(choice, { name: event.target.value }))}
            className="flex-1 min-w-32 px-2.5 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-200 placeholder:text-zinc-500" />
          {!chosen.is_temporary && kept.length > 1 && (
            <>
              <button type="button" aria-label="Move the combination earlier" title="Move the combination earlier" disabled={place === 0}
                onClick={() => onChange(withChosenMoved(choice, -1))} className={smallButton}>
                <ChevronLeft size={14} />
              </button>
              <button type="button" aria-label="Move the combination later" title="Move the combination later" disabled={place === kept.length - 1}
                onClick={() => onChange(withChosenMoved(choice, 1))} className={smallButton}>
                <ChevronRight size={14} />
              </button>
            </>
          )}
          <button type="button" disabled={full} onClick={() => onChange(withDuplicate(choice))} className={smallButton}>
            <Copy size={12} /> Duplicate
          </button>
          {canRemoveChosen(choice) && removingId !== chosen.id && (
            <button type="button" onClick={() => setRemovingId(chosen.id)} className={smallButton}>
              <Trash2 size={12} /> Delete
            </button>
          )}
        </div>
        {canRemoveChosen(choice) && removingId === chosen.id && (
          <div role="group" aria-label="Delete the combination" className="flex flex-wrap items-center gap-1.5 text-xs text-zinc-300">
            <span className="min-w-0 break-words">Delete "{combinationName(chosen)}"?</span>
            <button type="button" autoFocus onClick={() => setRemovingId('')} className={smallButton}>Cancel</button>
            <button type="button" onClick={() => { setRemovingId(''); onChange(withoutChosen(choice)); }}
              className="px-2.5 py-1.5 text-xs rounded-lg bg-red-600 text-white hover:bg-red-500">Delete</button>
          </div>
        )}
        <div role="group" aria-label="Colors of the combination" className="flex flex-wrap gap-1">
          <Choice label="My colors" pressed={!isReadyMade} onClick={() => { if (isReadyMade) setSource(CUSTOM_COLORS); }} />
          <Choice label="Ready-made" pressed={isReadyMade}
            onClick={() => { if (!isReadyMade) setSource(lastReadyMade.current[chosen.id] ?? RANDOM_COLORS); }} />
        </div>
        {isReadyMade ? (
          <PresetSelect key={chosen.id} sets={readyMade} value={chosen.source} onChange={setSource} />
        ) : (
          <ColorPaletteEditor key={chosen.id} colors={chosen.colors} onChange={colors => onChange(withChanged(choice, { colors }))} />
        )}
        {isReadyMade && (
          <div className="flex flex-wrap items-center gap-2">
            {isRandom && musicPlays && <Choice label="New random colors" pressed={false} onClick={onNewRandom} />}
            {readyMadeColors.length > 0 && (
              <button type="button" disabled={full} className={smallButton}
                onClick={() => onChange(withCopiedColors(choice, chosenSet?.name ?? combinationName(chosen), readyMadeColors))}>
                <Copy size={12} /> {isRandom ? 'Keep these colors' : 'Copy to edit'}
              </button>
            )}
            <p className="text-xs text-zinc-500">
              {readyMadeColors.length > 0 ? 'Adds a combination with these as My colors.'
                : isRandom ? 'The app picks colors that suit each other when the music starts.' : ''}
            </p>
          </div>
        )}
      </div>
    </div>
  );
}
