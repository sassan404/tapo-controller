import { ViewLogsLink } from '../components/ViewLogsLink';
import type { SegmentColor } from '../segmentAnimation';
import { RANDOM_COLORS } from './colorSets';
import {
  BeatCountChoice, Choice, labelClassName, MusicSection, MusicStyleSettings, RowLabel, rowClassName, Slider, SmoothnessSlider, StyleChoice,
} from './MusicStyleSettings';
import { COLOR_REACTION_LABELS, ColorReaction, MusicChoices, STYLE_LABELS } from './musicChoices';
import { HINTS } from './musicHints';
import { RuleEditor } from './RuleEditor';
import { SideLights } from './SideLights';
import { TouchControls } from './TouchControls';

/** What the beat and note extras do now. */
function extrasWording({ strict_colors, white_flash, note_tint, use_rules, style }: MusicChoices) {
  const sentences = [
    white_flash && (use_rules ? 'Flash rules on the beat turn white, and rules may use White.'
      : style === 'pulse' ? 'Each beat flashes white first.' : 'White flashes show only with the Pulse style.'),
    note_tint && (strict_colors ? 'The color closest to the note stays bright and the others dim.' : 'The colors move towards the color of the note.'),
  ];
  return sentences.filter(Boolean).join(' ');
}

/** How the lights and colors change with what the app detects. */
export function ReactSection({ choices, colors, hasOneColor, calming, rulesMessage, rulesError, onChange, onMyRules }: {
  choices: MusicChoices;
  /** The colors a rule can pick, or empty while they are unknown. */
  colors: SegmentColor[];
  hasOneColor: boolean;
  /** Whether the flash limiter holds back many frames. */
  calming: boolean;
  rulesMessage: string;
  rulesError: string;
  onChange: (changed: Partial<MusicChoices>) => void;
  onMyRules: () => void;
}) {
  const { style, use_rules: usesRules, color_reaction: reaction } = choices;
  const changesColors = !usesRules && style !== 'wave';
  const usesSmoothness = !usesRules && (
    style === 'pulse' || style === 'sparkle' || style === 'drums' || (style !== 'wave' && reaction === 'next_color_on_beat')
  );
  const extras = extrasWording(choices);
  const { detect } = choices;
  const setPauses = (changed: Partial<MusicChoices['detect']>) => onChange({ detect: { ...detect, ...changed } });

  return (
    <MusicSection title="React" explanation="How the lights and colors change with what the app detects.">
      <div className={rowClassName}>
        <span className={labelClassName} id="music-style">Style</span>
        <div role="group" aria-labelledby="music-style" className="flex flex-wrap gap-1.5">
          {(Object.keys(STYLE_LABELS) as MusicChoices['style'][]).map(listed => (
            <StyleChoice key={listed} style={listed} pressed={!usesRules && style === listed}
              onClick={() => onChange({ style: listed, use_rules: false })} />
          ))}
          <button type="button" aria-pressed={usesRules} onClick={onMyRules}
            className={`flex min-w-[112px] flex-1 flex-col items-start rounded-lg px-3 py-2 text-left transition-colors ${usesRules ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}>
            <span className="text-xs font-medium">My rules</span>
            <span className={`mt-1 text-[10px] leading-tight ${usesRules ? 'text-violet-100' : 'text-zinc-500'}`}>Your own sound → light rules.</span>
          </button>
        </div>
      </div>
      {rulesMessage && <p role="status" className="text-xs text-amber-400">{rulesMessage}</p>}
      {rulesError && <p role="alert" className="text-xs text-red-400 break-words">{rulesError} <ViewLogsLink /></p>}

      {usesRules ? (
        <RuleEditor rules={choices.rules} onChange={rules => onChange({ rules })}
          colorChoices={colors} colorCountHint={choices.colors === RANDOM_COLORS ? 4 : undefined} calming={calming}
          strictColors={choices.strict_colors} allowsWhite={!choices.strict_colors || choices.white_flash}
          onTurnOffStrictColors={() => onChange({ strict_colors: false })} />
      ) : (
        <MusicStyleSettings choices={choices} onChange={onChange} />
      )}
      {!usesRules && style === 'pulse' && (
        <BeatCountChoice label="Flash every" hint={HINTS.flashEvery} value={choices.beats_per_flash} onChange={beats_per_flash => onChange({ beats_per_flash })} />
      )}

      {changesColors && (
        <>
          <div className={rowClassName}>
            <RowLabel id="music-color-change" label="Color change" hint={HINTS.colorChange} />
            <div role="group" aria-labelledby="music-color-change" className="flex flex-wrap gap-1">
              {(Object.keys(COLOR_REACTION_LABELS) as ColorReaction[]).map(listed => (
                <Choice key={listed} label={COLOR_REACTION_LABELS[listed]} pressed={reaction === listed}
                  onClick={() => onChange({ color_reaction: listed })} />
              ))}
            </div>
          </div>
          {reaction === 'next_color_on_beat' && (
            <BeatCountChoice label="Color every" hint={HINTS.colorEvery} value={choices.beats_per_color} onChange={beats_per_color => onChange({ beats_per_color })} />
          )}
        </>
      )}
      {!usesRules && hasOneColor && (
        <p className="text-xs text-zinc-500">This palette has only one color, so the colors cannot change.</p>
      )}

      <div className="flex flex-wrap gap-4">
        <Slider label="Strength" hint={HINTS.strength} value={choices.strength} onChange={strength => onChange({ strength })} />
        {changesColors && reaction !== 'next_color_on_beat' && reaction !== 'off' && (
          <Slider label="Color amount" hint={HINTS.colorAmount} value={choices.color_amount} onChange={color_amount => onChange({ color_amount })} />
        )}
        {usesSmoothness && (
          <SmoothnessSlider value={choices.smoothness} onChange={smoothness => onChange({ smoothness, flash_shape: null })} />
        )}
      </div>

      <div className={rowClassName}>
        <RowLabel id="music-extras" label="Extras" hint={HINTS.extras} />
        <div className="flex-1 min-w-0 space-y-1.5">
          <div role="group" aria-labelledby="music-extras" className="flex flex-wrap gap-1">
            <Choice label="White flash on beats" pressed={choices.white_flash} onClick={() => onChange({ white_flash: !choices.white_flash })} />
            <Choice label="Tint beats to the note" pressed={choices.note_tint} onClick={() => onChange({ note_tint: !choices.note_tint })} />
            <Choice label="Go dark when the music stops" pressed={detect.dark_in_pauses} onClick={() => setPauses({ dark_in_pauses: !detect.dark_in_pauses })} />
          </div>
          {extras && <p className="text-xs text-zinc-500">{extras}</p>}
        </div>
      </div>
      {detect.dark_in_pauses && (
        <div className="flex">
          <Slider label="Go dark after" hint={HINTS.pauses} value={detect.pause_milliseconds} lowest={200} highest={3000} step={100}
            format={value => `${(value / 1000).toFixed(1)} s of silence`} onChange={pause_milliseconds => setPauses({ pause_milliseconds })} />
        </div>
      )}
      <SideLights choices={choices} onChange={onChange} />

      <TouchControls touch={choices.touch} onChange={touch => onChange({ touch })}
        trembleNote={choices.strict_colors ? 'brightness only, to keep your colors' : undefined} />
    </MusicSection>
  );
}
