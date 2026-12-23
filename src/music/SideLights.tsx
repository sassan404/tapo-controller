import { defaultLightRule, LightRule, MAXIMUM_LIGHT_RULES, MusicChoices } from './musicChoices';
import { HINTS } from './musicHints';
import { RowLabel, rowClassName } from './MusicStyleSettings';

/** Each side of the sound fills its half of the strip, from the middle outwards. */
const SIDE_RULES: LightRule[] = [
  { ...defaultLightRule(), sound: 'left', effect: 'fill', area: { from_percent: 0, to_percent: 50, mirrored: false }, start: 'end' },
  { ...defaultLightRule(), sound: 'right', effect: 'fill', area: { from_percent: 50, to_percent: 100, mirrored: false }, start: 'start' },
];

/** Adds the rules that light the side of the strip where the sound is. */
export function SideLights({ choices, onChange }: { choices: MusicChoices; onChange: (changed: Partial<MusicChoices>) => void }) {
  const lightsSides = choices.use_rules && SIDE_RULES.every(side => choices.rules.some(rule => rule.enabled && rule.sound === side.sound));
  const hasRoom = choices.rules.length + SIDE_RULES.length <= MAXIMUM_LIGHT_RULES;
  return (
    <div className={rowClassName}>
      <RowLabel id="side-lights" label="Left and right" hint={HINTS.sides} />
      <div role="group" aria-labelledby="side-lights" className="flex flex-1 flex-wrap items-center gap-2">
        <button type="button" disabled={lightsSides || !hasRoom}
          onClick={() => onChange({ use_rules: true, rules: [...choices.rules, ...SIDE_RULES] })}
          className="px-3 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 hover:bg-zinc-700 transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
          Light each side
        </button>
        <span className="text-xs text-zinc-500">
          {choices.sourceKind === 'room' ? 'Only for the sound of this computer. A microphone hears both sides the same.'
            : lightsSides ? 'Each side lights its half of the strip. Change it in My rules.'
            : !hasRoom ? 'My rules is full. Remove a rule or two first.'
            : 'Adds two rules to My rules and turns it on.'}
        </span>
      </div>
    </div>
  );
}
