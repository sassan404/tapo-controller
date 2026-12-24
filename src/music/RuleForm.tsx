import { useId, useState } from 'react';
import { Hint } from '../components/Hint';
import type { SegmentColor } from '../segmentAnimation';
import { segmentStyle } from '../segmentStyle';
import {
  correctedLightRule, hasRange, LightRule, RULE_EFFECT_LABELS, RULE_EFFECTS_FOR_SOUND, RULE_SOUND_GROUPS, RULE_SOUND_LABELS,
  RuleColor, RuleEffect, RuleSound, SoundRange, SpectrumBands, WAVE_START_LABELS, WaveStart, withEffect,
} from './musicChoices';
import { HINTS } from './musicHints';
import { BeatCountChoice, Choice, labelClassName, RowLabel, rowClassName, Slider, SmoothnessSlider } from './MusicStyleSettings';
import { RangeSliders, SOUND_RANGES } from './OwnRangePicker';
import { hitsHaveStrength, isSamePlace, onlyMovesColors, RULE_EFFECT_HELP, RULE_PLACES, RULE_SOUND_HELP } from './ruleWords';

const selectClassName = 'px-2 py-1.5 bg-zinc-900 border border-zinc-800 rounded-lg text-sm text-zinc-200';

/** The colors that a rule can pick, and whether it may be white. */
export interface RuleColorChoices {
  /** The different lit colors, in the order in which the app counts them. Empty while they are unknown. */
  colors: SegmentColor[];
  /** For Random colors, which are chosen only when the music starts. */
  countHint?: number;
  /** White shows only with White flash on beats. */
  allowsWhite: boolean;
  onAllowWhite: () => void;
}

export function WhiteNote({ onAllowWhite }: { onAllowWhite: () => void }) {
  return (
    <p role="note" className="text-xs text-zinc-500">
      White needs White flash on beats, as only your chosen colors show otherwise.{' '}
      <button type="button" onClick={onAllowWhite} className="text-violet-400 underline hover:text-violet-300">
        Turn White flash on beats on
      </button>
    </p>
  );
}

/** Which part of the sound a rule follows. */
function RangeChoice({ id, rule, onChange }: { id: string; rule: LightRule; onChange: (range: SoundRange | null) => void }) {
  const [wantsSliders, setWantsSliders] = useState(false);
  const { range, sound } = rule;
  // A held note without a range is looked for where voices are
  const shown = range ?? (sound === 'held_note' ? SOUND_RANGES.Voices : null);
  // Nobody sings as deep as the bass or as high as the cymbals
  const choices = Object.entries(SOUND_RANGES).filter(([label]) => sound !== 'held_note' || label === 'Voices');
  const known = choices.find(([, ends]) => shown?.lowest === ends.lowest && shown.highest === ends.highest)?.[0];
  const isCustom = wantsSliders || (shown !== null && !known);
  return (
    <div className={rowClassName}>
      <RowLabel id={`${id}-range`} label="Part of the sound" hint={HINTS.ruleRange} />
      <div className="flex-1 space-y-3">
        <div role="group" aria-labelledby={`${id}-range`} className="flex flex-wrap gap-1">
          {choices.map(([label, ends]) => (
            <Choice key={label} label={label} pressed={!isCustom && known === label} onClick={() => { setWantsSliders(false); onChange({ ...ends }); }} />
          ))}
          {sound !== 'held_note' && (
            <Choice label="As in Detect" pressed={!isCustom && shown === null} onClick={() => { setWantsSliders(false); onChange(null); }} />
          )}
          <Choice label="Another part" pressed={isCustom} onClick={() => { setWantsSliders(true); onChange(shown ?? { ...SOUND_RANGES.Voices }); }} />
        </div>
        {isCustom && shown && <div className="flex flex-wrap gap-4"><RangeSliders range={shown} onChange={onChange} /></div>}
      </div>
    </div>
  );
}

/** Everything that can be changed in one rule: the sound, what it does, where, and the details of that. */
export function RuleForm({ rule, colorChoices, onChange }: {
  rule: LightRule;
  colorChoices: RuleColorChoices;
  onChange: (rule: LightRule) => void;
}) {
  const id = useId();
  const [wantsCustom, setWantsCustom] = useState(false);
  const { sound, effect, area, color } = rule;
  const { colors, countHint, allowsWhite, onAllowWhite } = colorChoices;
  const update = (changed: Partial<LightRule>) => onChange(correctedLightRule({ ...rule, ...changed }));
  const effects = RULE_EFFECTS_FOR_SOUND[sound];
  const isCustom = wantsCustom || !RULE_PLACES.some(place => isSamePlace(place.area, area));
  const usesColor = !onlyMovesColors(rule);
  const louder = hitsHaveStrength(rule) && rule.louder_is_brighter;
  const usesSpeed = effect === 'ripple' || effect === 'color_wave' || effect === 'trail';
  const usesSmoothness = effect === 'flash' || effect === 'sparkle' || effect === 'next_color';
  const colorCount = Math.max(colors.length, countHint ?? 0, typeof color === 'object' ? color.set_color + 1 : 0);
  const setColor = (picked: RuleColor) => update({ color: picked });

  return (
    <div className="space-y-4 border-t border-zinc-800 pt-3">
      <div className={rowClassName}>
        <label htmlFor={`${id}-sound`} className={labelClassName}>Sound</label>
        <div className="space-y-1">
          <select id={`${id}-sound`} aria-describedby={`${id}-sound-help`} value={sound} className={selectClassName}
            onChange={event => {
              const picked = event.target.value as RuleSound;
              const fitting = RULE_EFFECTS_FOR_SOUND[picked];
              onChange(withEffect({ ...rule, sound: picked }, fitting.includes(effect) ? effect : fitting[0]));
            }}>
            {Object.entries(RULE_SOUND_GROUPS).map(([group, sounds]) => (
              <optgroup key={group} label={group}>
                {sounds.map(listed => <option key={listed} value={listed}>{RULE_SOUND_LABELS[listed]}</option>)}
              </optgroup>
            ))}
          </select>
          <p id={`${id}-sound-help`} className="text-xs text-zinc-500">{RULE_SOUND_HELP[sound]}</p>
        </div>
      </div>

      {hasRange(rule) && <RangeChoice key={sound} id={id} rule={rule} onChange={range => update({ range })} />}

      <div className={rowClassName}>
        {effects.length > 1
          ? <label htmlFor={`${id}-effect`} className={labelClassName}>What it does</label>
          : <span className={labelClassName}>What it does</span>}
        <div className="space-y-1">
          {effects.length > 1 && (
            <select id={`${id}-effect`} aria-describedby={`${id}-effect-help`} value={effect} className={selectClassName}
              onChange={event => onChange(withEffect(rule, event.target.value as RuleEffect))}>
              {effects.map(listed => <option key={listed} value={listed}>{RULE_EFFECT_LABELS[listed]}</option>)}
            </select>
          )}
          <p id={`${id}-effect-help`} className={effects.length > 1 ? 'text-xs text-zinc-500' : 'text-xs text-zinc-500 sm:pt-2'}>{RULE_EFFECT_HELP[effect]}</p>
        </div>
      </div>

      {sound === 'beat' && (
        <BeatCountChoice label="On every" hint={HINTS.ruleEvery} value={rule.every_beats} onChange={every_beats => update({ every_beats })} />
      )}

      <div className={rowClassName}>
        <span id={`${id}-place`} className={labelClassName}>Where</span>
        <div className="flex-1 space-y-3">
          <div role="group" aria-labelledby={`${id}-place`} className="flex flex-wrap gap-1">
            {RULE_PLACES.map(place => (
              <Choice key={place.label} label={place.label} pressed={!isCustom && isSamePlace(area, place.area)}
                onClick={() => { setWantsCustom(false); update({ area: { ...place.area } }); }} />
            ))}
            <Choice label="Another part" pressed={isCustom} onClick={() => setWantsCustom(true)} />
          </div>
          {isCustom && (
            <>
              <div className="flex flex-wrap gap-4">
                <Slider label="From" value={Math.round(area.from_percent)} onChange={from_percent => update({ area: { ...area, from_percent } })} />
                <Slider label="To" value={Math.round(area.to_percent)} onChange={to_percent => update({ area: { ...area, to_percent } })} />
              </div>
              <label className="flex items-center gap-2 text-sm text-zinc-300">
                <input type="checkbox" checked={area.mirrored} onChange={event => update({ area: { ...area, mirrored: event.target.checked } })} />
                The same part from the other end too
              </label>
            </>
          )}
        </div>
      </div>

      {usesColor && (
        <div className={rowClassName}>
          <RowLabel id={`${id}-color`} label="Color" hint={HINTS.ruleColor} />
          <div className="flex-1 space-y-1.5">
            <div role="group" aria-labelledby={`${id}-color`} className="flex flex-wrap gap-1">
              <Choice label="As on the strip" pressed={color === 'own'} onClick={() => setColor('own')} />
              <Choice label="White" pressed={color === 'white'} disabled={!allowsWhite} onClick={() => setColor('white')} />
              {Array.from({ length: colorCount }, (_, number) => (
                <Choice key={number} label={`Color ${number + 1}`} pressed={typeof color === 'object' && color.set_color === number}
                  onClick={() => setColor({ set_color: number })}>
                  {colors[number] && <span aria-hidden="true" className="inline-block w-3 h-3 rounded-full" style={segmentStyle(colors[number], 1)} />}
                </Choice>
              ))}
            </div>
            {!allowsWhite && <WhiteNote onAllowWhite={onAllowWhite} />}
          </div>
        </div>
      )}

      {(usesSpeed || effect === 'fill') && (
        <div className={rowClassName}>
          <RowLabel id={`${id}-start`} label="Start from" hint={HINTS.startFrom} />
          <div role="group" aria-labelledby={`${id}-start`} className="flex flex-wrap gap-1">
            {(Object.keys(WAVE_START_LABELS) as WaveStart[]).map(start => (
              <Choice key={start} label={WAVE_START_LABELS[start]} pressed={rule.start === start} onClick={() => update({ start })} />
            ))}
          </div>
        </div>
      )}
      {effect === 'spectrum' && (
        <div className={rowClassName}>
          <RowLabel id={`${id}-bands`} label="Parts" hint={HINTS.bands} />
          <div role="group" aria-labelledby={`${id}-bands`} className="flex flex-wrap gap-1">
            {([3, 8, 16] as SpectrumBands[]).map(bands => (
              <Choice key={bands} label={`${bands}`} pressed={rule.bands === bands} onClick={() => update({ bands })} />
            ))}
          </div>
        </div>
      )}

      {hitsHaveStrength(rule) && (
        <div className="flex items-center gap-1.5">
          <label className="flex items-center gap-2 text-sm text-zinc-300">
            <input type="checkbox" checked={louder} onChange={event => update({ louder_is_brighter: event.target.checked })} />
            Louder hits shine brighter
          </label>
          <Hint about="Louder hits shine brighter" hint={HINTS.louderIsBrighter} />
        </div>
      )}

      <div className="flex flex-wrap gap-4">
        {louder && (
          <Slider label="Softest hit" hint={HINTS.softestHit} value={Math.round(Math.min(rule.darkest, rule.brightness) * 100)}
            onChange={darkest => update({ darkest: darkest / 100, brightness: Math.max(rule.brightness, darkest / 100) })} />
        )}
        {usesColor && (
          <Slider label={louder ? 'Loudest hit' : 'Brightness'} hint={HINTS.ruleBrightness} value={Math.round(rule.brightness * 100)} onChange={brightness => update({ brightness: brightness / 100 })} />
        )}
        {usesSpeed && (
          <Slider label="Speed" hint={HINTS.speed} value={rule.speed} lowest={10} highest={45} step={1} format={value => `${value} segments/s`} onChange={speed => update({ speed })} />
        )}
        {effect === 'ripple' && (
          <Slider label="Tail" hint={HINTS.tail} value={rule.tail} lowest={6} highest={20} step={1} format={value => `${value} segments`} onChange={tail => update({ tail })} />
        )}
        {effect === 'sparkle' && (
          <Slider label="Lights each time" hint={HINTS.sparkleCount} value={rule.count} lowest={1} highest={6} step={1} format={value => `${value}`} onChange={count => update({ count })} />
        )}
        {effect === 'patches' && (
          <Slider label="Patches" hint={HINTS.patchCount} value={rule.count} lowest={1} highest={6} step={1} format={value => `${value}`} onChange={count => update({ count })} />
        )}
        {(effect === 'sparkle' || effect === 'patches') && (
          <Slider label="Size" hint={HINTS.spotSize} value={rule.size} lowest={effect === 'patches' ? 3 : 1} highest={15} step={1}
            format={value => value === 1 ? '1 light' : `${value} lights`} onChange={size => update({ size })} />
        )}
        {sound === 'held_note' && (
          <Slider label="Grows for" hint={HINTS.growSeconds} value={rule.grow_seconds} lowest={1} highest={8} step={1} format={value => `${value} s`} onChange={grow_seconds => update({ grow_seconds })} />
        )}
        {effect === 'color_wave' && (
          <Slider label="Glow behind it" hint={HINTS.ruleLength} value={rule.fade_milliseconds} lowest={100} highest={2000} step={50}
            format={value => `${(value / 1000).toFixed(2)} s`} onChange={fade_milliseconds => update({ fade_milliseconds })} />
        )}
        {usesSmoothness && (
          <SmoothnessSlider value={rule.smoothness} onChange={smoothness => update({ smoothness, flash_shape: null, automatic_fade: false })} />
        )}
        {effect === 'follow_color' && (
          <Slider label="Color amount" hint={HINTS.colorAmount} value={Math.round(rule.amount * 100)} onChange={amount => update({ amount: amount / 100 })} />
        )}
      </div>
    </div>
  );
}
