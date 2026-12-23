import { useState } from 'react';
import { invoke } from '../invoke';
import type { SegmentColor } from '../segmentAnimation';
import { segmentStyle } from '../segmentStyle';
import {
  correctedLightRule, defaultLightRule, LightRule, MAXIMUM_LIGHT_RULES, MAXIMUM_RULE_COLORS,
  RULE_EFFECT_LABELS, RULE_EFFECTS_FOR_SOUND, RULE_SOUND_GROUPS, RULE_SOUND_LABELS, RuleArea, RuleColor, RuleEffect, RuleSound,
  SpectrumBands,
} from './musicChoices';
import { Choice, labelClassName, rowClassName, Slider, SmoothnessSlider } from './MusicStyleSettings';

const STARTS = {
  center: 'Center',
  ends: 'Both ends',
  start: 'Start',
  end: 'End',
} as const;

const AREA_PRESETS: { key: string; label: string; area: RuleArea }[] = [
  { key: 'whole', label: 'Whole', area: { from_percent: 0, to_percent: 100, mirrored: false } },
  { key: 'middle', label: 'Middle', area: { from_percent: 33, to_percent: 67, mirrored: false } },
  { key: 'ends', label: 'Ends', area: { from_percent: 0, to_percent: 20, mirrored: true } },
  { key: 'first_half', label: 'First half', area: { from_percent: 0, to_percent: 50, mirrored: false } },
  { key: 'second_half', label: 'Second half', area: { from_percent: 50, to_percent: 100, mirrored: false } },
];

function areaMatches(area: RuleArea, preset: RuleArea): boolean {
  return area.from_percent === preset.from_percent
    && area.to_percent === preset.to_percent
    && area.mirrored === preset.mirrored;
}

function effectUsesStart(effect: RuleEffect): boolean {
  return effect === 'ripple' || effect === 'color_wave' || effect === 'fill' || effect === 'trail';
}

function effectUsesSpeed(effect: RuleEffect): boolean {
  return effect === 'ripple' || effect === 'color_wave' || effect === 'trail';
}

function effectUsesColor(effect: RuleEffect): boolean {
  return effect !== 'next_color' && effect !== 'follow_color';
}

function RuleRow({ rule, index, total, onChange, onMove, onCopy, onDelete, onTest, colorChoices, colorCountHint, strictColors, allowsWhite, onTurnOffStrictColors }: {
  rule: LightRule;
  index: number;
  total: number;
  onChange: (rule: LightRule) => void;
  onMove: (direction: -1 | 1) => void;
  onCopy: () => void;
  onDelete: () => void;
  onTest: () => void;
  colorChoices: SegmentColor[];
  colorCountHint?: number;
  strictColors: boolean;
  /** Whether the color White is shown, as with White flash on beats. */
  allowsWhite: boolean;
  onTurnOffStrictColors: () => void;
}) {
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [customOpen, setCustomOpen] = useState(() => !AREA_PRESETS.some(preset => areaMatches(rule.area, preset.area)));
  const update = (changed: Partial<LightRule>) => onChange(correctedLightRule({ ...rule, ...changed }));
  const number = index + 1;
  const soundEffects = RULE_EFFECTS_FOR_SOUND[rule.sound];
  const usesColor = effectUsesColor(rule.effect);
  const usesEveryBeats = rule.sound === 'beat';
  const usesStart = effectUsesStart(rule.effect);
  const usesSpeed = effectUsesSpeed(rule.effect);
  const usesTail = rule.effect === 'ripple';
  const usesCount = rule.effect === 'sparkle';
  const usesFade = rule.effect === 'color_wave';
  const usesSmoothness = rule.effect === 'flash' || rule.effect === 'sparkle' || rule.effect === 'next_color';
  const usesBands = rule.effect === 'spectrum';
  const usesAmount = rule.effect === 'follow_color';
  const hasSettings = usesColor || usesEveryBeats || usesStart || usesSpeed || usesTail || usesCount
    || usesFade || usesSmoothness || usesBands || usesAmount;
  const strictNote = (
    <p role="note" className="text-xs text-zinc-500">
      {allowsWhite ? 'Colour of the note is' : 'White and Colour of the note are'} off while Only my colors is on, so no other colors appear.{' '}
      <button type="button" onClick={onTurnOffStrictColors}
        className="text-violet-400 underline hover:text-violet-300">
        Turn Only my colors off
      </button>
    </p>
  );
  const uniqueColors = colorChoices
    .filter((color, position, all) => all.findIndex(other => JSON.stringify(other) === JSON.stringify(color)) === position)
    .slice(0, MAXIMUM_RULE_COLORS);
  const colorOptionCount = Math.max(uniqueColors.length, colorCountHint ?? 0, typeof rule.color === 'object' ? rule.color.set_color + 1 : 0);
  const setColor = (color: RuleColor) => update({ color });

  return (
    <li className="rounded-lg bg-zinc-950/50 p-3 space-y-2">
      <div className="flex flex-wrap items-center gap-2 text-sm">
        <span className="text-zinc-400">When</span>
        <select aria-label={`Sound of rule ${number}`} value={rule.sound}
          onChange={event => {
            const sound = event.target.value as RuleSound;
            const fitting = RULE_EFFECTS_FOR_SOUND[sound];
            const effect = fitting.includes(rule.effect) ? rule.effect : fitting[0];
            update({ sound, effect });
          }}
          className="px-2 py-1 bg-zinc-900 border border-zinc-800 rounded-lg text-zinc-200">
          {Object.entries(RULE_SOUND_GROUPS).map(([group, sounds]) => (
            <optgroup key={group} label={group}>
              {sounds.map(sound => <option key={sound} value={sound}>{RULE_SOUND_LABELS[sound]}</option>)}
            </optgroup>
          ))}
        </select>
        <span aria-hidden="true" className="text-zinc-500">→</span>
        <select aria-label={`Effect of rule ${number}`} value={rule.effect}
          onChange={event => update({ effect: event.target.value as RuleEffect })}
          className="px-2 py-1 bg-zinc-900 border border-zinc-800 rounded-lg text-zinc-200">
          {soundEffects.map(effect => <option key={effect} value={effect}>{RULE_EFFECT_LABELS[effect]}</option>)}
        </select>
        <span className="text-zinc-400">on</span>
        <div role="group" aria-label={`Area of rule ${number}`} className="flex flex-wrap gap-1">
          {AREA_PRESETS.map(preset => (
            <Choice key={preset.key} label={preset.label}
              pressed={!customOpen && areaMatches(rule.area, preset.area)}
              onClick={() => { setCustomOpen(false); update({ area: { ...preset.area } }); }} />
          ))}
          <Choice label="Custom" pressed={customOpen} onClick={() => setCustomOpen(true)} />
        </div>
      </div>

      {customOpen && (
        <div className="space-y-2">
          <div className="flex flex-wrap gap-4">
            <Slider label="From" value={Math.round(rule.area.from_percent)} onChange={from_percent => update({ area: { ...rule.area, from_percent } })} />
            <Slider label="To" value={Math.round(rule.area.to_percent)} onChange={to_percent => update({ area: { ...rule.area, to_percent } })} />
          </div>
          <label className="flex items-center gap-2 text-sm text-zinc-300">
            <input type="checkbox" checked={rule.area.mirrored}
              onChange={event => update({ area: { ...rule.area, mirrored: event.target.checked } })} />
            Mirrored
          </label>
        </div>
      )}

      <div className="flex flex-wrap gap-1.5">
        <button type="button" aria-pressed={rule.enabled} aria-label={`Turn rule ${number} ${rule.enabled ? 'off' : 'on'}`}
          onClick={() => update({ enabled: !rule.enabled })}
          className={`px-2 py-1 text-xs rounded-lg ${rule.enabled ? 'bg-violet-600 text-white' : 'bg-zinc-800 text-zinc-400'}`}>
          {rule.enabled ? 'On' : 'Off'}
        </button>
        <button type="button" aria-label={`Test rule ${number}`} onClick={onTest}
          className="px-2 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 hover:bg-zinc-700">
          Test
        </button>
        <button type="button" aria-label={`Move rule ${number} up`} disabled={index === 0} onClick={() => onMove(-1)}
          className="px-2 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40">
          Up
        </button>
        <button type="button" aria-label={`Move rule ${number} down`} disabled={index === total - 1} onClick={() => onMove(1)}
          className="px-2 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40">
          Down
        </button>
        <button type="button" aria-label={`Copy rule ${number}`} disabled={total >= MAXIMUM_LIGHT_RULES} onClick={onCopy}
          className="px-2 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40">
          Copy
        </button>
        <button type="button" aria-label={`Delete rule ${number}`} onClick={onDelete}
          className="px-2 py-1 text-xs rounded-lg bg-zinc-800 text-red-300 hover:bg-zinc-700">
          Delete
        </button>
        <button type="button" aria-label={`Settings for rule ${number}`} aria-expanded={settingsOpen}
          onClick={() => setSettingsOpen(open => !open)}
          className="px-2 py-1 text-xs rounded-lg bg-zinc-800 text-zinc-300 hover:bg-zinc-700">
          Settings
        </button>
      </div>

      {!settingsOpen && strictColors && usesColor
        && ((rule.color === 'white' && !allowsWhite) || rule.color === 'note_light') && strictNote}

      {settingsOpen && (
        <div className="space-y-3 border-t border-zinc-800 pt-3">
          {usesColor && (
            <div className={rowClassName}>
              <span className={labelClassName}>Color</span>
              <div role="group" aria-label={`Color of rule ${number}`} className="flex flex-wrap gap-1">
                <Choice label="Own" pressed={rule.color === 'own'} onClick={() => setColor('own')} />
                <Choice label="White" pressed={rule.color === 'white'} disabled={!allowsWhite}
                  onClick={() => setColor('white')} />
                <Choice label="Colour of the note" pressed={rule.color === 'note_light'} disabled={strictColors}
                  onClick={() => setColor('note_light')} />
                {Array.from({ length: colorOptionCount }, (_, colorIndex) => (
                  <Choice key={colorIndex} label={`Color ${colorIndex + 1}`}
                    pressed={typeof rule.color === 'object' && rule.color.set_color === colorIndex}
                    onClick={() => setColor({ set_color: colorIndex })}>
                    {uniqueColors[colorIndex] && (
                      <span aria-hidden="true" className="inline-block w-3 h-3 rounded-full"
                        style={segmentStyle(uniqueColors[colorIndex], 1)} />
                    )}
                  </Choice>
                ))}
              </div>
            </div>
          )}
          {strictColors && usesColor && strictNote}

          <div className="flex flex-wrap gap-4">
            {usesColor && (
              <Slider label="Brightness" value={Math.round(rule.brightness * 100)}
                onChange={brightness => update({ brightness: brightness / 100 })} />
            )}
            {usesSpeed && (
              <Slider label="Speed" value={rule.speed} lowest={10} highest={45} step={1}
                format={value => `${value} segments/s`} onChange={speed => update({ speed })} />
            )}
            {usesTail && (
              <Slider label="Tail" value={rule.tail} lowest={6} highest={20} step={1}
                format={value => `${value} segments`} onChange={tail => update({ tail })} />
            )}
            {usesCount && (
              <Slider label="Count" value={rule.count} lowest={1} highest={6} step={1}
                format={value => `${value}`} onChange={count => update({ count })} />
            )}
            {usesFade && (
              <Slider label="Fade" value={rule.fade_milliseconds} lowest={100} highest={2000} step={50}
                format={value => `${value} ms`} onChange={fade_milliseconds => update({ fade_milliseconds })} />
            )}
            {usesSmoothness && (
              <SmoothnessSlider value={rule.smoothness}
                onChange={smoothness => update({ smoothness, flash_shape: null, automatic_fade: false })} />
            )}
            {usesAmount && (
              <Slider label="Amount" value={Math.round(rule.amount * 100)}
                onChange={amount => update({ amount: amount / 100 })} />
            )}
          </div>

          {usesEveryBeats && (
            <div className={rowClassName}>
              <span className={labelClassName}>Every</span>
              <div role="group" aria-label={`Beats for rule ${number}`} className="flex flex-wrap gap-1">
                {([1, 2, 4] as const).map(beats => (
                  <Choice key={beats} label={`${beats} ${beats === 1 ? 'beat' : 'beats'}`}
                    pressed={rule.every_beats === beats} onClick={() => update({ every_beats: beats })} />
                ))}
              </div>
            </div>
          )}

          {usesStart && (
            <div className={rowClassName}>
              <span className={labelClassName}>Start from</span>
              <div role="group" aria-label={`Start of rule ${number}`} className="flex flex-wrap gap-1">
                {(Object.keys(STARTS) as (keyof typeof STARTS)[]).map(start => (
                  <Choice key={start} label={STARTS[start]} pressed={rule.start === start}
                    onClick={() => update({ start })} />
                ))}
              </div>
            </div>
          )}

          {usesBands && (
            <div className={rowClassName}>
              <span className={labelClassName}>Bands</span>
              <div role="group" aria-label={`Bands for rule ${number}`} className="flex flex-wrap gap-1">
                {([3, 8, 16] as SpectrumBands[]).map(bands => (
                  <Choice key={bands} label={`${bands}`} pressed={rule.bands === bands}
                    onClick={() => update({ bands })} />
                ))}
              </div>
            </div>
          )}

          {!hasSettings && <p className="text-xs text-zinc-500">This effect has no extra settings.</p>}
        </div>
      )}
    </li>
  );
}

/** The user's rules: when a sound plays, show an effect on part of the strip. */
export function RuleEditor({ rules, onChange, colorChoices, colorCountHint, calming, strictColors, allowsWhite, onTurnOffStrictColors }: {
  rules: LightRule[];
  onChange: (rules: LightRule[]) => void;
  colorChoices: SegmentColor[];
  /** For Random colors, which are chosen only when the music starts. */
  colorCountHint?: number;
  calming: boolean;
  strictColors: boolean;
  /** Whether the color White is shown, as with White flash on beats. */
  allowsWhite: boolean;
  onTurnOffStrictColors: () => void;
}) {
  const [testError, setTestError] = useState('');
  const atLimit = rules.length >= MAXIMUM_LIGHT_RULES;

  const testRule = (index: number) => {
    setTestError('');
    invoke('test_light_rule', { index }).catch(error => setTestError(String(error)));
  };

  const move = (index: number, direction: -1 | 1) => {
    const target = index + direction;
    if (target < 0 || target >= rules.length) return;
    const reordered = [...rules];
    [reordered[index], reordered[target]] = [reordered[target], reordered[index]];
    onChange(reordered);
  };

  const copy = (index: number) => {
    if (atLimit) return;
    const original = rules[index];
    const copyRule = correctedLightRule({
      ...original,
      area: { ...original.area },
      color: typeof original.color === 'object' ? { ...original.color } : original.color,
    });
    onChange([...rules.slice(0, index + 1), copyRule, ...rules.slice(index + 1)]);
  };

  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between gap-2">
        <h3 className="text-sm font-medium text-zinc-300">My rules</h3>
        <button type="button" disabled={atLimit} onClick={() => onChange([...rules, defaultLightRule()])}
          className="px-3 py-1.5 text-xs rounded-lg bg-zinc-800 text-zinc-300 enabled:hover:bg-zinc-700 disabled:opacity-40">
          Add rule
        </button>
      </div>
      {atLimit && <p className="text-xs text-zinc-500">You can have at most 8 rules.</p>}
      {rules.length === 0 && <p className="text-xs text-zinc-500">No rules yet. Add one to choose which sound lights which part of the strip.</p>}
      <ul className="space-y-2">
        {rules.map((rule, index) => (
          <RuleRow key={index} rule={rule} index={index} total={rules.length}
            colorChoices={colorChoices}
            colorCountHint={colorCountHint}
            strictColors={strictColors}
            allowsWhite={allowsWhite}
            onTurnOffStrictColors={onTurnOffStrictColors}
            onChange={updated => onChange(rules.map((item, position) => position === index ? updated : item))}
            onMove={direction => move(index, direction)}
            onCopy={() => copy(index)}
            onDelete={() => onChange(rules.filter((_, position) => position !== index))}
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
