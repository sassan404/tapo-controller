import { Choice, RowLabel, rowClassName, Slider } from './MusicStyleSettings';
import { HIGHEST_FREQUENCY, LOWEST_FREQUENCY, NARROWEST_RANGE, OwnRange } from './musicChoices';
import { HINTS } from './musicHints';
import { HeardLight } from './SoundMeter';

const RANGES: Record<string, Pick<OwnRange, 'lowest' | 'highest'>> = {
  'Deep bass': { lowest: 40, highest: 120 },
  Voices: { lowest: 300, highest: 3000 },
  Cymbals: { lowest: 6000, highest: 16000 },
};

/** The sliders move in even musical steps from 0 to 100, as the ear hears. */
const positionOf = (frequency: number) => (
  Math.round(100 * Math.log(frequency / LOWEST_FREQUENCY) / Math.log(HIGHEST_FREQUENCY / LOWEST_FREQUENCY))
);
const frequencyAt = (position: number) => (
  Math.round(LOWEST_FREQUENCY * Math.pow(HIGHEST_FREQUENCY / LOWEST_FREQUENCY, position / 100))
);
const frequencyLabel = (frequency: number) => frequency < 1000 ? `${frequency} Hz` : `${(frequency / 1000).toFixed(1)} kHz`;

/** Picks a part of the sound for the rules My range and My range hit. */
export function OwnRangePicker({ range, onChange }: { range: OwnRange; onChange: (range: OwnRange) => void }) {
  return (
    <>
      <div className={rowClassName}>
        <RowLabel id="own-range" label="My range" hint={HINTS.ownRange} />
        <div role="group" aria-labelledby="own-range" className="flex flex-wrap gap-1">
          {Object.entries(RANGES).map(([label, ends]) => (
            <Choice key={label} label={label} pressed={range.lowest === ends.lowest && range.highest === ends.highest}
              onClick={() => onChange({ ...range, ...ends })} />
          ))}
        </div>
      </div>
      <div className="flex flex-wrap gap-4">
        <Slider label="From" value={positionOf(range.lowest)} format={() => frequencyLabel(range.lowest)}
          onChange={position => onChange({ ...range, lowest: Math.min(frequencyAt(position), Math.floor(range.highest / NARROWEST_RANGE)) })} />
        <Slider label="To" value={positionOf(range.highest)} format={() => frequencyLabel(range.highest)}
          onChange={position => onChange({ ...range, highest: Math.max(frequencyAt(position), Math.ceil(range.lowest * NARROWEST_RANGE)) })} />
        <Slider label="My range strength" light={<HeardLight of={['own']} />} value={range.threshold} lowest={1.5} highest={12} step={0.1}
          format={value => `${value.toFixed(1)}×`} onChange={threshold => onChange({ ...range, threshold })} />
      </div>
    </>
  );
}
