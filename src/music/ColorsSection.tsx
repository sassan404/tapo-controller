import { useEffect, useRef } from 'react';
import { ColorSet, CUSTOM_COLORS, RANDOM_COLORS, RANDOM_SET } from './colorSets';
import { CombinationPicker } from './CombinationPicker';
import { Choice, MusicSection, RowLabel, rowClassName } from './MusicStyleSettings';
import type { MusicChoices } from './musicChoices';
import { HINTS } from './musicHints';
import { PresetSelect } from './PresetSelect';

/** The colors that the music plays with. */
export function ColorsSection({ choices, colorSets, musicPlays, onChange, onRandom }: {
  choices: MusicChoices;
  /** Empty until they have been listed. */
  colorSets: ColorSet[];
  musicPlays: boolean;
  onChange: (changed: Partial<MusicChoices>) => void;
  /** Picks fresh colors when Random was chosen already. */
  onRandom: () => void;
}) {
  const isReadyMade = choices.colors !== CUSTOM_COLORS;
  // So that Ready-made comes back to it after a look at My colors
  const lastReadyMade = useRef(RANDOM_COLORS);
  useEffect(() => {
    if (isReadyMade) lastReadyMade.current = choices.colors;
  }, [isReadyMade, choices.colors]);
  const chooseReadyMade = (key: string) => {
    if (key === RANDOM_COLORS) onRandom();
    else onChange({ colors: key });
  };

  return (
    <MusicSection title="Colors" explanation="Which colors are on the strip.">
      <div className={rowClassName}>
        <RowLabel id="music-colors" label="Colors" hint={HINTS.colors} />
        <div className="flex-1 min-w-0 space-y-3">
          <div role="group" aria-labelledby="music-colors" className="flex flex-wrap gap-1">
            <Choice label="My colors" pressed={choices.colors === CUSTOM_COLORS} onClick={() => onChange({ colors: CUSTOM_COLORS })} />
            <Choice label="Ready-made" pressed={isReadyMade} onClick={() => { if (!isReadyMade) chooseReadyMade(lastReadyMade.current); }} />
          </div>
          {choices.colors === CUSTOM_COLORS && (
            <CombinationPicker choice={{ combinations: choices.combinations, combination_id: choices.combination_id }} onChange={onChange} />
          )}
          {isReadyMade && <PresetSelect sets={[RANDOM_SET, ...colorSets]} value={choices.colors} onChange={chooseReadyMade} />}
          {choices.colors === RANDOM_COLORS && (
            <div className="flex flex-wrap items-center gap-2">
              {musicPlays && <Choice label="New random colors" pressed={false} onClick={onRandom} />}
              <p className="text-xs text-zinc-500">The app picks colors that suit each other when the music starts.</p>
            </div>
          )}
        </div>
      </div>

      <div className={rowClassName}>
        <RowLabel label="Mixing" hint={HINTS.onlyMyColors} />
        <div className="flex-1 min-w-0 space-y-1.5">
          <Choice label="Only my colors" pressed={choices.strict_colors} onClick={() => onChange({ strict_colors: !choices.strict_colors })} />
          <p className="text-xs text-zinc-500">
            {choices.strict_colors ? 'Only the selected colors are shown.' : 'Colors may mix, and other colors may appear.'}
          </p>
        </div>
      </div>
    </MusicSection>
  );
}
