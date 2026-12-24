import { hasSideRules, MAXIMUM_LIGHT_RULES, missingSideRules, MusicChoices, withoutSideRules } from './musicChoices';
import { HINTS } from './musicHints';
import { Choice, RowLabel, rowClassName } from './MusicStyleSettings';

/** Lights the side of the strip where the sound is, with two rules in My rules. */
export function SideLights({ choices, onChange, onLightSides }: {
  choices: MusicChoices;
  onChange: (changed: Partial<MusicChoices>) => void;
  onLightSides: () => void;
}) {
  const { rules, use_rules: usesRules } = choices;
  const isOn = hasSideRules(choices);
  const withoutSides = withoutSideRules(rules);
  // Sides that were changed in My rules are the user's own rules
  const canTurnOff = isOn && withoutSides.length < rules.length;
  const hasRoom = rules.length + missingSideRules(rules).length <= MAXIMUM_LIGHT_RULES;
  return (
    <div className={rowClassName}>
      <RowLabel id="side-lights" label="Left and right" hint={HINTS.sides} />
      <div role="group" aria-labelledby="side-lights" className="flex flex-1 flex-wrap items-center gap-2">
        <Choice label="Light each side" pressed={isOn} disabled={isOn ? !canTurnOff : !hasRoom}
          onClick={() => (isOn ? onChange({ rules: withoutSides, use_rules: withoutSides.length > 0 }) : onLightSides())} />
        <span className="text-xs text-zinc-500">
          {choices.sourceKind === 'room' ? 'Only for the sound of this computer. A microphone hears both sides the same.'
            : isOn ? 'Each side lights its half of the strip. Change it in My rules.'
            : !hasRoom ? 'My rules is full. Remove a rule or two first.'
            : usesRules ? 'Adds two rules to My rules.'
            : rules.length > 0 ? 'Adds two rules to the ones you have in My rules, which then play instead of this pattern.'
            : 'Turns this pattern into My rules and adds two rules to it.'}
        </span>
      </div>
    </div>
  );
}
