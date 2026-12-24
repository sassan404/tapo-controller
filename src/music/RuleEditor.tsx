import { useId, useState } from 'react';
import { invoke } from '../invoke';
import { correctedLightRule, defaultLightRule, LightRule, MAXIMUM_LIGHT_RULES } from './musicChoices';
import { PatternCard } from './MusicStyleSettings';
import { RulePreview, RulesPreview } from './PatternPreview';
import { RuleColorChoices, RuleForm, WhiteNote } from './RuleForm';
import { RULE_IDEAS, SONG_RULES } from './ruleIdeas';
import { movesColors, onlyMovesColors, ruleSentence } from './ruleWords';

const smallButtonClassName = 'px-2.5 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40 disabled:cursor-not-allowed';

/** The nearest rule before or after this one that moves colors too, as only their order changes anything. */
function colorNeighbour(rules: LightRule[], index: number, direction: -1 | 1): number | null {
  if (!movesColors(rules[index])) return null;
  for (let other = index + direction; other >= 0 && other < rules.length; other += direction) {
    if (movesColors(rules[other])) return other;
  }
  return null;
}

/** One rule as a sentence, which opens to change it. */
function RuleRow({ rule, number, isOpen, musicPlays, hasRoom, colorChoices, onToggle, onChange, onEarlier, onLater, onCopy, onDelete, onTest }: {
  rule: LightRule;
  number: number;
  isOpen: boolean;
  musicPlays: boolean;
  /** Whether there may be one more rule. */
  hasRoom: boolean;
  colorChoices: RuleColorChoices;
  onToggle: () => void;
  onChange: (rule: LightRule) => void;
  /** Null where the order changes nothing. */
  onEarlier: (() => void) | null;
  onLater: (() => void) | null;
  onCopy: () => void;
  onDelete: () => void;
  onTest: () => void;
}) {
  const { allowsWhite, onAllowWhite } = colorChoices;
  const testNote = !rule.enabled ? 'Turn the rule on to test it.' : !musicPlays ? 'Start the music to test it.' : undefined;
  return (
    <li className="rounded-lg bg-zinc-950/50 p-3 space-y-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className={`min-w-[200px] flex-1 space-y-1.5 ${rule.enabled ? '' : 'opacity-50'}`}>
          <p className="text-sm text-zinc-200">{ruleSentence(rule)}</p>
          <RulePreview rule={rule} colors={colorChoices.colors} />
        </div>
        <div className="flex flex-wrap gap-1.5">
          <button type="button" aria-pressed={rule.enabled} aria-label={`Rule ${number} is ${rule.enabled ? 'on' : 'off'}`}
            onClick={() => onChange(correctedLightRule({ ...rule, enabled: !rule.enabled }))}
            className={`px-2.5 py-1 text-xs rounded-lg ${rule.enabled ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-400'}`}>
            {rule.enabled ? 'On' : 'Off'}
          </button>
          <button type="button" aria-label={`Test rule ${number}`} title={testNote} disabled={testNote !== undefined} onClick={onTest} className={smallButtonClassName}>
            Test
          </button>
          <button type="button" aria-label={`${isOpen ? 'Close' : 'Edit'} rule ${number}`} aria-expanded={isOpen} onClick={onToggle} className={smallButtonClassName}>
            {isOpen ? 'Done' : 'Edit'}
          </button>
        </div>
      </div>

      {!isOpen && rule.color === 'white' && !onlyMovesColors(rule) && !allowsWhite && <WhiteNote onAllowWhite={onAllowWhite} />}
      {isOpen && (
        <>
          <RuleForm rule={rule} colorChoices={colorChoices} onChange={onChange} />
          <div className="flex flex-wrap items-center justify-end gap-1.5">
            {(onEarlier || onLater) && (
              <>
                <span className="mr-auto text-xs text-zinc-500">Several rules move the colors. Where they meet, the lower one wins.</span>
                <button type="button" aria-label={`Move rule ${number} up`} disabled={!onEarlier} onClick={onEarlier ?? undefined} className={smallButtonClassName}>Up</button>
                <button type="button" aria-label={`Move rule ${number} down`} disabled={!onLater} onClick={onLater ?? undefined} className={smallButtonClassName}>Down</button>
              </>
            )}
            <button type="button" aria-label={`Copy rule ${number}`} disabled={!hasRoom} onClick={onCopy} className={smallButtonClassName}>Copy</button>
            <button type="button" aria-label={`Delete rule ${number}`} onClick={onDelete}
              className="px-2.5 py-1 text-xs rounded-lg bg-zinc-800 text-red-300 hover:bg-zinc-700">
              Delete
            </button>
          </div>
        </>
      )}
    </li>
  );
}

/** Ready-made rules to add, or an empty start. */
function RuleIdeas({ id, colorChoices, hasRoomForSong, onSong, onPick, onScratch, onClose }: {
  id: string;
  colorChoices: RuleColorChoices;
  hasRoomForSong: boolean;
  onSong: () => void;
  onPick: (rule: LightRule) => void;
  onScratch: () => void;
  onClose: () => void;
}) {
  return (
    <div id={id} role="group" aria-label="Ideas for a rule" className="space-y-2 rounded-lg border border-zinc-800 p-3">
      <p className="text-xs text-zinc-500">Pick an idea. You can change everything in it afterwards.</p>
      {hasRoomForSong ? (
        <div className="flex">
          <PatternCard name="Colors that follow the song" preview={<RulesPreview rules={SONG_RULES} colors={colorChoices.colors} />} onClick={onSong}
            description="Three rules at once, in your first three colors: patches that grow with the bass, patches that grow with a held note, and spots on each beat, brighter when it is louder. The strip is dark when quiet and white when loud. Your other rules are turned off, not deleted." />
        </div>
      ) : <p className="text-xs text-zinc-500">Colors that follow the song needs room for {SONG_RULES.length} rules. Delete some to use it.</p>}
      <div className="flex flex-wrap gap-1.5">
        {RULE_IDEAS.map(({ name, rule }) => (
          <PatternCard key={name} name={name} description={ruleSentence(rule)} preview={<RulePreview rule={rule} colors={colorChoices.colors} />}
            onClick={() => onPick(rule)} />
        ))}
      </div>
      <div className="flex flex-wrap justify-end gap-1.5">
        <button type="button" onClick={onScratch} className={smallButtonClassName}>Start from scratch</button>
        <button type="button" onClick={onClose} className={smallButtonClassName}>Cancel</button>
      </div>
    </div>
  );
}

/** The user's rules: what a sound does to a part of the strip. */
export function RuleEditor({ rules, onChange, onSong, colorChoices, calming, musicPlays }: {
  rules: LightRule[];
  onChange: (rules: LightRule[]) => void;
  /** Plays these rules with the strip dark in quiet moments and white in loud ones. */
  onSong: (rules: LightRule[]) => void;
  colorChoices: RuleColorChoices;
  /** Whether the flash limiter holds back many frames. */
  calming: boolean;
  musicPlays: boolean;
}) {
  const [openIndex, setOpenIndex] = useState<number | null>(null);
  const [showsIdeas, setShowsIdeas] = useState(false);
  const ideasId = useId();
  const [testError, setTestError] = useState('');
  const hasRoom = rules.length < MAXIMUM_LIGHT_RULES;
  const active = rules.filter(rule => rule.enabled);

  const testRule = (index: number) => {
    setTestError('');
    invoke('test_light_rule', { index }).catch(error => setTestError(String(error)));
  };

  /** Shows the rule that was changed open, wherever it is now. */
  const change = (changed: LightRule[], open: number | null) => {
    onChange(changed);
    setOpenIndex(open);
  };

  const swapWith = (index: number, other: number | null) => (other === null ? null : () => {
    const reordered = [...rules];
    [reordered[index], reordered[other]] = [reordered[other], reordered[index]];
    change(reordered, other);
  });

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <p className="min-w-[200px] flex-1 text-xs text-zinc-500">
          Each rule says what a sound does to the lights. All rules play together, and where they light the same place, the brightest shows.
          {!musicPlays && rules.length > 0 && ' Start the music to test a rule.'}
        </p>
        <button type="button" disabled={!hasRoom} aria-expanded={showsIdeas && hasRoom} aria-controls={showsIdeas && hasRoom ? ideasId : undefined}
          onClick={() => setShowsIdeas(shown => !shown)}
          className="px-3 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40">
          Add rule
        </button>
      </div>
      {showsIdeas && hasRoom && (
        <RuleIdeas id={ideasId} colorChoices={colorChoices} onClose={() => setShowsIdeas(false)}
          hasRoomForSong={rules.length + SONG_RULES.length <= MAXIMUM_LIGHT_RULES}
          onSong={() => {
            setShowsIdeas(false);
            setOpenIndex(null);
            onSong([...SONG_RULES, ...rules.map(rule => correctedLightRule({ ...rule, enabled: false }))]);
          }}
          onPick={rule => { setShowsIdeas(false); change([...rules, correctedLightRule(rule)], null); }}
          onScratch={() => { setShowsIdeas(false); change([...rules, defaultLightRule()], rules.length); }} />
      )}
      {!hasRoom && <p className="text-xs text-zinc-500">You can have at most {MAXIMUM_LIGHT_RULES} rules.</p>}
      {rules.length === 0 && <p className="text-xs text-zinc-500">No rules yet, so the lights stay dim. Add one to start.</p>}
      {active.length > 0 && active.every(onlyMovesColors) && (
        <p role="status" className="text-xs text-amber-400">Your rules only move the colors, so the lights stay dim. Add one that makes light, such as a flash on the beat.</p>
      )}
      <ul className="space-y-2">
        {rules.map((rule, index) => (
          <RuleRow key={index} rule={rule} number={index + 1} isOpen={openIndex === index} musicPlays={musicPlays} hasRoom={hasRoom}
            colorChoices={colorChoices}
            onToggle={() => setOpenIndex(openIndex === index ? null : index)}
            onChange={updated => onChange(rules.map((item, position) => position === index ? updated : item))}
            onEarlier={swapWith(index, colorNeighbour(rules, index, -1))}
            onLater={swapWith(index, colorNeighbour(rules, index, 1))}
            onCopy={() => change([...rules.slice(0, index + 1), correctedLightRule(rule), ...rules.slice(index + 1)], index + 1)}
            onDelete={() => change(rules.filter((_, position) => position !== index), null)}
            onTest={() => testRule(index)} />
        ))}
      </ul>
      {calming && (
        <p role="status" className="text-xs text-amber-400">
          The strip calms some flashes. Fewer or slower rules look smoother.
        </p>
      )}
      {testError && <p role="alert" className="text-xs text-red-400 break-words">{testError}</p>}
    </div>
  );
}
