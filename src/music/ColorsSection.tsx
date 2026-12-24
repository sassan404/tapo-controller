import { useEffect, useRef } from 'react';
import { ColorSet, CUSTOM_COLORS, RANDOM_COLORS } from './colorSets';
import { CombinationPicker } from './CombinationPicker';
import { Choice, MusicSection, RowLabel, rowClassName } from './MusicStyleSettings';
import type { MusicChoices } from './musicChoices';
import { HINTS } from './musicHints';
import { PresetSelect } from './PresetSelect';

/** The colors that the music plays with. */
export function ColorsSection({ choices, colorSets, onChange, onRandom }: {
  choices: MusicChoices;
  /** Empty until they have been listed. */
  colorSets: ColorSet[];
  onChange: (changed: Partial<MusicChoices>) => void;
  /** Picks fresh colors when Random was chosen already. */
  onRandom: () => void;
}) {
  const isPreset = choices.colors !== CUSTOM_COLORS && choices.colors !== RANDOM_COLORS;
  // So that Preset comes back to it after a look at the other options
  const lastPreset = useRef('');
  useEffect(() => {
    if (isPreset) lastPreset.current = choices.colors;
  }, [isPreset, choices.colors]);
  const choosePreset = () => {
    const preset = colorSets.find(set => set.key === lastPreset.current) ?? colorSets[0];
    if (!isPreset && preset) onChange({ colors: preset.key });
  };

  return (
    <MusicSection title="Colors" explanation="Which colors are on the strip.">
      <div className={rowClassName}>
        <RowLabel id="music-colors" label="Colors" hint={HINTS.colors} />
        <div className="flex-1 min-w-0 space-y-3">
          <div role="group" aria-labelledby="music-colors" className="flex flex-wrap gap-1">
            <Choice label="My colors" pressed={choices.colors === CUSTOM_COLORS} onClick={() => onChange({ colors: CUSTOM_COLORS })} />
            <Choice label="Random" pressed={choices.colors === RANDOM_COLORS} onClick={onRandom} />
            <Choice label="Preset" pressed={isPreset} disabled={!isPreset && colorSets.length === 0} onClick={choosePreset} />
          </div>
          {choices.colors === CUSTOM_COLORS && (
            <CombinationPicker choice={{ combinations: choices.combinations, combination_id: choices.combination_id }} onChange={onChange} />
          )}
          {isPreset && <PresetSelect sets={colorSets} value={choices.colors} onChange={colors => onChange({ colors })} />}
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
