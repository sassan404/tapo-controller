import { ColorPaletteEditor } from './ColorPaletteEditor';
import { ColorSet, CUSTOM_COLORS, RANDOM_COLORS } from './colorSets';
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
  return (
    <MusicSection title="Colors" explanation="Which colors are on the strip.">
      <div className={rowClassName}>
        <RowLabel id="music-colors" label="Colors" hint={HINTS.colors} />
        <div className="flex-1 min-w-0 space-y-3">
          <div role="group" aria-labelledby="music-colors" className="flex flex-wrap gap-1">
            <Choice label="My colors" pressed={choices.colors === CUSTOM_COLORS} onClick={() => onChange({ colors: CUSTOM_COLORS })} />
            <Choice label="Random" pressed={choices.colors === RANDOM_COLORS} onClick={onRandom} />
          </div>
          {choices.colors === CUSTOM_COLORS && (
            <ColorPaletteEditor colors={choices.custom_colors}
              onChange={custom_colors => onChange({ colors: CUSTOM_COLORS, custom_colors })} />
          )}
          <div className="space-y-1">
            <span className="block text-xs text-zinc-500">Or use a preset</span>
            <PresetSelect sets={colorSets} value={colorSets.some(set => set.key === choices.colors) ? choices.colors : ''}
              onChange={colors => onChange({ colors })} />
          </div>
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
