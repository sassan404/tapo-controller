import type { SegmentColor } from '../segmentAnimation';
import type { ColorSet } from './colorSets';
import { CombinationPicker } from './CombinationPicker';
import { MusicSection, RowLabel, rowClassName } from './MusicStyleSettings';
import type { MusicChoices } from './musicChoices';
import { HINTS } from './musicHints';

/** The colors that the music plays with. */
export function ColorsSection({ choices, colorSets, playingColors, musicPlays, onChange, onNewRandom }: {
  choices: MusicChoices;
  /** Empty until they have been listed. */
  colorSets: ColorSet[];
  /** What the music plays with now, for colors that only the app knows. */
  playingColors: SegmentColor[];
  musicPlays: boolean;
  onChange: (changed: Partial<MusicChoices>) => void;
  /** Picks fresh random colors while music plays. */
  onNewRandom: () => void;
}) {
  return (
    <MusicSection title="Colors" explanation="Which colors are on the strip.">
      <div className={rowClassName}>
        <RowLabel label="Combinations" hint={HINTS.colors} />
        <div className="flex-1 min-w-0">
          <CombinationPicker choice={{ combinations: choices.combinations, combination_id: choices.combination_id }}
            colorSets={colorSets} playingColors={playingColors} musicPlays={musicPlays} onChange={onChange} onNewRandom={onNewRandom} />
        </div>
      </div>
    </MusicSection>
  );
}
