import { ReactNode, useId } from 'react';
import { Hint } from '../components/Hint';
import { ViewLogsLink } from '../components/ViewLogsLink';
import type { SegmentColor } from '../segmentAnimation';
import { chosenCombination } from './colorCombinations';
import { RANDOM_COLORS } from './colorSets';
import {
  BeatCountChoice, Choice, MusicSection, MusicStyleSettings, PatternCard, RowLabel, rowClassName, Slider, SmoothnessSlider,
} from './MusicStyleSettings';
import {
  COLOR_CHANGES, MusicChoices, MusicStyle, settingsOfStyle, STYLE_DESCRIPTIONS, STYLE_GOOD_FOR, STYLE_GROUPS, STYLE_LABELS, styleDefaults, usesSmoothness,
} from './musicChoices';
import { isChosen } from './detectPresets';
import { ResetButton } from './FineTuneGroup';
import { HINTS } from './musicHints';
import { PatternPreview } from './PatternPreview';
import { LoudnessLimits } from './LoudnessLimits';
import { ReactFineTune } from './ReactFineTune';
import { RuleEditor } from './RuleEditor';
import { HeardMoment, useNotHeard } from './SoundMeter';

/** One step of React, in the order in which a user decides. */
function Step({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  const titleId = useId();
  return (
    <div role="group" aria-labelledby={titleId} className="space-y-3">
      <div className="flex items-center justify-between gap-2">
        <h4 id={titleId} className="text-sm font-medium text-zinc-300">{title}</h4>
        {action}
      </div>
      {children}
    </div>
  );
}

/** The sounds without which a pattern stands still. The others follow any music. */
const NEEDED_SOUNDS: Partial<Record<MusicStyle, { moments: HeardMoment[]; name: string }>> = {
  pulse: { moments: ['beat'], name: 'beats' },
  wave: { moments: ['beat'], name: 'beats' },
  ripple: { moments: ['beat'], name: 'beats' },
  drums: { moments: ['bass', 'middle', 'high'], name: 'drum hits' },
  sparkle: { moments: ['high'], name: 'high hits' },
};
const MISSING_AFTER_MILLISECONDS = 8000;

/** Says why a pattern stands still, when the music has nothing that it follows. */
function MissingSound({ style, needed: { moments, name } }: { style: MusicStyle; needed: { moments: HeardMoment[]; name: string } }) {
  const isMissing = useNotHeard(moments, MISSING_AFTER_MILLISECONDS);
  return (
    <p role="status" className={isMissing ? 'text-xs text-amber-400' : 'sr-only'}>
      {isMissing && `No ${name} heard for a while, so ${STYLE_LABELS[style]} stands still. Move Reacts to, under Detect, to the right, or pick a pattern under With the sound.`}
    </p>
  );
}

const SOUND_REACTIONS = { follow_tone: 'Low to high', follow_loudness: 'Quiet to loud' } as const;

/** What moves the colors, which every style but Wave leaves to the user. */
function ColorChange({ choices, onChange }: { choices: MusicChoices; onChange: (changed: Partial<MusicChoices>) => void }) {
  const { color_reaction: reaction } = choices;
  const followsSound = reaction === 'follow_tone' || reaction === 'follow_loudness';
  return (
    <>
      <div className={rowClassName}>
        <RowLabel id="music-color-change" label="Colors move" hint={HINTS.colorChange} />
        <div role="group" aria-labelledby="music-color-change" className="flex flex-wrap gap-1">
          {COLOR_CHANGES.map(({ label, reactions }) => {
            const isPressed = reactions.includes(reaction);
            return (
              <Choice key={label} label={label} pressed={isPressed}
                onClick={() => { if (!isPressed) onChange({ color_reaction: reactions[0] }); }} />
            );
          })}
        </div>
      </div>
      {followsSound && (
        <div className={rowClassName}>
          <RowLabel id="music-color-sound" label="Follow" hint={HINTS.colorSound} />
          <div role="group" aria-labelledby="music-color-sound" className="flex flex-wrap gap-1">
            {(Object.keys(SOUND_REACTIONS) as (keyof typeof SOUND_REACTIONS)[]).map(listed => (
              <Choice key={listed} label={SOUND_REACTIONS[listed]} pressed={reaction === listed} onClick={() => onChange({ color_reaction: listed })} />
            ))}
          </div>
        </div>
      )}
      {reaction === 'next_color_on_beat' && (
        <BeatCountChoice label="Color every" hint={HINTS.colorEvery} value={choices.beats_per_color} onChange={beats_per_color => onChange({ beats_per_color })} />
      )}
      {reaction !== 'next_color_on_beat' && reaction !== 'off' && (
        <div className="flex">
          <Slider label="Color amount" hint={HINTS.colorAmount} value={choices.color_amount} onChange={color_amount => onChange({ color_amount })}
            format={value => (value === 100 && reaction !== 'follow_mood' ? 'One color at a time' : `${value}%`)} />
        </div>
      )}
    </>
  );
}

/** How the lights and colors change with what the app detects. */
export function ReactSection({ choices, colors, hasOneColor, musicPlays, calming, rulesMessage, rulesError, onChange, onStyle, onMyRules, onLightSides }: {
  choices: MusicChoices;
  /** The colors a rule can pick, or empty while they are unknown. */
  colors: SegmentColor[];
  hasOneColor: boolean;
  musicPlays: boolean;
  /** Whether the flash limiter holds back many frames. */
  calming: boolean;
  rulesMessage: string;
  rulesError: string;
  onChange: (changed: Partial<MusicChoices>) => void;
  onStyle: (style: MusicStyle) => void;
  onMyRules: () => void;
  onLightSides: () => void;
}) {
  const { style, use_rules: usesRules } = choices;
  const changesColors = !usesRules && style !== 'wave';
  const atFirst = styleDefaults(choices);
  const needed = usesRules ? undefined : NEEDED_SOUNDS[style];

  return (
    <MusicSection title="React" explanation="How the lights and colors change with what the app detects.">
      <Step title="Pick a pattern">
        {Object.entries(STYLE_GROUPS).map(([group, styles]) => (
          <div key={group} role="group" aria-label={group} className="space-y-1">
            <p className="text-xs text-zinc-500">{group}</p>
            <div className="flex flex-wrap gap-1.5">
              {styles.map(listed => (
                <PatternCard key={listed} name={STYLE_LABELS[listed]} description={STYLE_DESCRIPTIONS[listed]} goodFor={STYLE_GOOD_FOR[listed]}
                  preview={<PatternPreview style={listed} settings={settingsOfStyle(choices, listed)} colors={colors} />}
                  pressed={!usesRules && style === listed} onClick={() => onStyle(listed)} />
              ))}
            </div>
          </div>
        ))}
        <div role="group" aria-label="Build your own" className="space-y-1">
          <p className="text-xs text-zinc-500">Build your own</p>
          <div className="flex">
            <PatternCard name="My rules" description="You decide which sound makes which light, and where. It starts from the pattern you picked."
              pressed={usesRules} onClick={onMyRules} />
          </div>
        </div>
      </Step>
      {rulesMessage && <p role="status" className="text-xs text-amber-400">{rulesMessage}</p>}
      {rulesError && <p role="alert" className="text-xs text-red-400 break-words">{rulesError} <ViewLogsLink /></p>}

      <Step title={`Adjust ${usesRules ? 'My rules' : STYLE_LABELS[style]}`}
        action={!usesRules && <ResetButton label={`Reset ${STYLE_LABELS[style]}`} disabled={isChosen(choices, atFirst)} onClick={() => onChange(atFirst)} />}>
        {needed && <MissingSound key={style} style={style} needed={needed} />}
        {usesRules ? (
          <RuleEditor rules={choices.rules} onChange={rules => onChange({ rules })}
            onSong={rules => onChange({ rules, use_loudness: true, strength: 100 })}
            calming={calming} musicPlays={musicPlays}
            colorChoices={{
              colors, countHint: colors.length === 0 && chosenCombination(choices).source === RANDOM_COLORS ? 4 : undefined,
              allowsWhite: choices.white_flash, onAllowWhite: () => onChange({ white_flash: true }),
            }} />
        ) : (
          <MusicStyleSettings choices={choices} onChange={onChange} />
        )}
        {!usesRules && style === 'pulse' && (
          <BeatCountChoice label="Flash every" hint={HINTS.flashEvery} value={choices.beats_per_flash} onChange={beats_per_flash => onChange({ beats_per_flash })} />
        )}
        <div className="flex flex-wrap gap-4">
          <Slider label="Strength" hint={HINTS.strength} value={choices.strength} onChange={strength => onChange({ strength })} />
          {usesSmoothness(choices) && (
            <SmoothnessSlider value={choices.smoothness} onChange={smoothness => onChange({ smoothness, flash_shape: null })} />
          )}
        </div>
        {(usesRules || style === 'pulse') && (
          <div className="flex items-center gap-1.5">
            <label className="flex items-center gap-2 text-sm text-zinc-300">
              <input type="checkbox" checked={choices.white_flash} onChange={event => onChange({ white_flash: event.target.checked })} />
              White flash on beats
            </label>
            <Hint about="White flash on beats" hint={HINTS.whiteFlash} />
          </div>
        )}
      </Step>

      {changesColors && (
        <Step title="How the colors move">
          {hasOneColor
            ? <p className="text-xs text-zinc-500">You chose only one color, so the colors cannot move.</p>
            : <ColorChange choices={choices} onChange={onChange} />}
        </Step>
      )}

      <Step title="Quiet and loud">
        <LoudnessLimits choices={choices} onChange={onChange} />
      </Step>

      <ReactFineTune choices={choices} onChange={onChange} onLightSides={onLightSides} />
    </MusicSection>
  );
}
