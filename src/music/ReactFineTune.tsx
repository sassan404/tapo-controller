import { Hint } from '../components/Hint';
import { isChosen } from './detectPresets';
import { FineTuneGroup, useOpenGroup } from './FineTuneGroup';
import { DEFAULT_TOUCH } from './lightTouch';
import { Slider } from './MusicStyleSettings';
import { DEFAULT_DETECT, hasSideRules, MusicChoices, withoutSideRules } from './musicChoices';
import { HINTS } from './musicHints';
import { SideLights } from './SideLights';
import { TouchControls } from './TouchControls';

const REACT_GROUPS = { finish: 'Finishing touches', pauses: 'When the music stops', sides: 'Left and right' } as const;
type ReactGroup = keyof typeof REACT_GROUPS;
const GROUPS = Object.keys(REACT_GROUPS) as ReactGroup[];

/** One group as it was at first. */
function groupDefaults(choices: MusicChoices, group: ReactGroup): Partial<MusicChoices> {
  switch (group) {
    case 'finish': return { touch: { ...DEFAULT_TOUCH }, note_tint: false };
    case 'pauses': {
      const { dark_in_pauses, pause_milliseconds } = DEFAULT_DETECT;
      return { detect: { ...choices.detect, dark_in_pauses, pause_milliseconds } };
    }
    case 'sides': {
      if (!hasSideRules(choices)) return {};
      const rules = withoutSideRules(choices.rules);
      return { rules, use_rules: rules.length > 0 };
    }
  }
}

/** What a closed group is set to. */
function groupSummary(choices: MusicChoices, group: ReactGroup): string {
  const { touch, detect } = choices;
  switch (group) {
    case 'finish':
      return [touch.echo > 0 && 'Echo', touch.tremble > 0 && 'Tremble', touch.vividness !== DEFAULT_TOUCH.vividness && 'Vividness', choices.note_tint && 'Note']
        .filter(Boolean).join(', ') || 'None';
    case 'pauses': return detect.dark_in_pauses ? `Dark after ${(detect.pause_milliseconds / 1000).toFixed(1)} s` : 'Lights stay on';
    case 'sides': return hasSideRules(choices) ? 'Each side lights its half' : 'Off';
  }
}

/** The settings of React that few songs need, closed until they are wanted. */
export function ReactFineTune({ choices, onChange, onLightSides }: {
  choices: MusicChoices;
  onChange: (changed: Partial<MusicChoices>) => void;
  onLightSides: () => void;
}) {
  const { openGroup, toggleGroup } = useOpenGroup('react-open-group', GROUPS);
  const { detect } = choices;
  const setPauses = (changed: Partial<MusicChoices['detect']>) => onChange({ detect: { ...detect, ...changed } });

  const groupSettings = (group: ReactGroup) => {
    switch (group) {
      case 'finish':
        return (
          <>
            <TouchControls touch={choices.touch} onChange={touch => onChange({ touch })} trembleNote="brightness only, to keep your colors" />
            <div className="flex items-center gap-1.5">
              <label className="flex items-center gap-2 text-sm text-zinc-300">
                <input type="checkbox" checked={choices.note_tint} onChange={event => onChange({ note_tint: event.target.checked })} />
                Brighten the note's color
              </label>
              <Hint about="Brighten the note's color" hint={HINTS.noteTint} />
            </div>
          </>
        );
      case 'pauses':
        return (
          <>
            <div className="flex items-center gap-1.5">
              <label className="flex items-center gap-2 text-sm text-zinc-300">
                <input type="checkbox" checked={detect.dark_in_pauses} onChange={event => setPauses({ dark_in_pauses: event.target.checked })} />
                Go dark when the music stops
              </label>
              <Hint about="Go dark when the music stops" hint={HINTS.darkInPauses} />
            </div>
            {detect.dark_in_pauses && (
              <div className="flex">
                <Slider label="Go dark after" hint={HINTS.pauses} value={detect.pause_milliseconds} lowest={200} highest={3000} step={100}
                  format={value => `${(value / 1000).toFixed(1)} s of silence`} onChange={pause_milliseconds => setPauses({ pause_milliseconds })} />
              </div>
            )}
          </>
        );
      case 'sides':
        return <SideLights choices={choices} onChange={onChange} onLightSides={onLightSides} />;
    }
  };

  return (
    <div className="space-y-1.5">
      <p className="text-sm text-zinc-400">Fine-tune</p>
      {GROUPS.map(group => {
        const isChanged = !isChosen(choices, groupDefaults(choices, group));
        return (
          <FineTuneGroup key={group} title={REACT_GROUPS[group]} summary={groupSummary(choices, group)} isChanged={isChanged}
            isOpen={openGroup === group} onToggle={() => toggleGroup(group)}
            canReset={isChanged} onReset={() => onChange(groupDefaults(choices, group))}>
            {groupSettings(group)}
          </FineTuneGroup>
        );
      })}
    </div>
  );
}
