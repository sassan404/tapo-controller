import type { SegmentColor } from '../segmentAnimation';
import { CUSTOM_COLORS } from './colorSets';
import { correctedPaletteColors, DEFAULT_PALETTE_COLORS, withMoved } from './paletteColors';

/** New ones stop here. The temporary one does not count. */
export const MAXIMUM_COMBINATIONS = 12;
export const LONGEST_COMBINATION_NAME = 40;
/** How far the colors of a new combination are turned from the chosen one, so that both look different. */
const NEW_HUE_TURN = 45;
/** Paler colors look the same after a turn. */
const PALEST_TURNED = 15;
const FIRST_NAME = 'Colors';

/** Own or ready-made colors, under a name. */
export interface ColorCombination {
  /** Stays the same when the name or the colors change, so that other settings can refer to it. */
  id: string;
  name: string;
  /** `custom` for its own colors, or else the key of the ready-made ones, as MusicSettings has it. */
  source: string;
  /** Its own colors, which stay while it uses ready-made ones. */
  colors: SegmentColor[];
  /** From a look, a scene or a surprise. The next one takes its place unless it is kept. */
  is_temporary: boolean;
}

/** There is always at least one that is kept, and at most one temporary one, the last. One of them is chosen,
 * and plays. */
export interface CombinationChoice {
  combinations: ColorCombination[];
  combination_id: string;
}

export function chosenCombination({ combinations, combination_id }: CombinationChoice): ColorCombination {
  return combinations.find(({ id }) => id === combination_id) ?? combinations[0];
}

export const combinationName = ({ name }: ColorCombination) => name.trim() || 'Unnamed';

/** The name itself, or with the first number that is free. */
function freeName(name: string, combinations: ColorCombination[]): string {
  // A copy of "Sunset 2" is "Sunset 3"
  const base = name.trim().replace(/ \d{1,2}$/, '').slice(0, LONGEST_COMBINATION_NAME - 4);
  const isTaken = (tried: string) => combinations.some(combination => combinationName(combination) === tried);
  if (!isTaken(base)) return base;
  let number = 2;
  while (isTaken(`${base} ${number}`)) number += 1;
  return `${base} ${number}`;
}

export const keptCombinations = ({ combinations }: CombinationChoice) => combinations.filter(({ is_temporary }) => !is_temporary);

export const isFull = (choice: CombinationChoice) => keptCombinations(choice).length >= MAXIMUM_COMBINATIONS;

function withAdded(choice: CombinationChoice, name: string, source: string, colors: SegmentColor[], is_temporary = false): CombinationChoice {
  const kept = keptCombinations(choice);
  const temporary = is_temporary ? [] : choice.combinations.filter(combination => combination.is_temporary);
  const added = { id: crypto.randomUUID(), name: freeName(name, kept), source, colors: colors.map(color => ({ ...color })), is_temporary };
  return { combinations: [...kept, added, ...temporary], combination_id: added.id };
}

export function withNewCombination(choice: CombinationChoice): CombinationChoice {
  const { colors } = chosenCombination(choice);
  const canTurn = colors.some(color => 'hue' in color && color.saturation >= PALEST_TURNED && color.brightness > 0);
  const turned = (canTurn ? colors : DEFAULT_PALETTE_COLORS).map(color => (
    'color_temp' in color ? color : { ...color, hue: (color.hue + NEW_HUE_TURN) % 360 }
  ));
  return withAdded(choice, FIRST_NAME, CUSTOM_COLORS, turned);
}

export function withDuplicate(choice: CombinationChoice): CombinationChoice {
  const chosen = chosenCombination(choice);
  return withAdded(choice, combinationName(chosen), chosen.source, chosen.colors);
}

/** Adds a combination with these as its own colors, to edit them. */
export function withCopiedColors(choice: CombinationChoice, name: string, colors: SegmentColor[]): CombinationChoice {
  return withAdded(choice, name, CUSTOM_COLORS, colors);
}

/** Keeps the chosen one, which was temporary, under a name of its own. */
export function withKept(choice: CombinationChoice): CombinationChoice {
  const others = keptCombinations(choice);
  return withChanged(choice, { is_temporary: false, name: freeName(combinationName(chosenCombination(choice)), others) });
}

/** Changes the chosen one. */
export function withChanged(choice: CombinationChoice, changed: Partial<Omit<ColorCombination, 'id'>>): CombinationChoice {
  const { id: combination_id } = chosenCombination(choice);
  return {
    combinations: choice.combinations.map(combination => (combination.id === combination_id ? { ...combination, ...changed } : combination)),
    combination_id,
  };
}

/** Moves the chosen one among those that are kept. */
export function withChosenMoved(choice: CombinationChoice, direction: -1 | 1): CombinationChoice {
  const kept = keptCombinations(choice);
  const { id: combination_id } = chosenCombination(choice);
  const moved = withMoved(kept, kept.findIndex(({ id }) => id === combination_id), direction);
  return { combinations: [...moved, ...choice.combinations.filter(({ is_temporary }) => is_temporary)], combination_id };
}

/** The last one that is kept stays. */
export function canRemoveChosen(choice: CombinationChoice): boolean {
  return chosenCombination(choice).is_temporary || keptCombinations(choice).length > 1;
}

/** Removes the chosen one and chooses its neighbor. */
export function withoutChosen(choice: CombinationChoice): CombinationChoice {
  if (!canRemoveChosen(choice)) return choice;
  const index = choice.combinations.indexOf(chosenCombination(choice));
  const combinations = choice.combinations.filter((_, other) => other !== index);
  return { combinations, combination_id: combinations[Math.min(index, combinations.length - 1)].id };
}

/** Chooses the combination that is the same, or else shows a temporary one. Those that are kept stay as they are. */
function withVisiting(
  choice: CombinationChoice, name: string, source: string, colors: SegmentColor[], isSame: (combination: ColorCombination) => boolean,
): CombinationChoice {
  const chosen = chosenCombination(choice);
  const same = isSame(chosen) ? chosen : choice.combinations.find(isSame);
  return same ? { combinations: choice.combinations, combination_id: same.id } : withAdded(choice, name, source, colors, true);
}

/** The own colors of a look. */
export function withColorsOfLook(choice: CombinationChoice, name: string, colors: SegmentColor[]): CombinationChoice {
  const text = JSON.stringify(colors);
  return withVisiting(choice, name, CUSTOM_COLORS, colors, ({ source, colors: own }) => source === CUSTOM_COLORS && JSON.stringify(own) === text);
}

/** Ready-made colors from a look, a scene or a surprise. */
export function withSource(choice: CombinationChoice, name: string, source: string): CombinationChoice {
  return withVisiting(choice, name, source, chosenCombination(choice).colors, combination => combination.source === source);
}

/** As they were stored. Older choices had one palette, or several, and one source for all of them. */
export function correctedCombinations({ combinations, combination_id, colors: olderSource, custom_colors: olderColors }: Record<string, unknown>): CombinationChoice {
  const corrected: ColorCombination[] = [];
  for (const combination of Array.isArray(combinations) ? combinations : []) {
    if (typeof combination !== 'object' || combination === null) continue;
    const { id, name, source, colors, is_temporary } = combination as Record<string, unknown>;
    if (typeof id !== 'string' || id === '' || corrected.some(other => other.id === id)) continue;
    const isOlder = typeof source !== 'string' || source === '';
    const kept = typeof name === 'string' ? name.slice(0, LONGEST_COMBINATION_NAME) : '';
    corrected.push({
      id,
      // My colors is now what a combination uses, so it would be a confusing name
      name: isOlder ? kept.replace(/^My colors(?=$| \d+$)/, FIRST_NAME) : kept,
      source: isOlder ? CUSTOM_COLORS : source,
      colors: correctedPaletteColors(colors),
      is_temporary: is_temporary === true,
    });
  }
  const kept = corrected.filter(combination => !combination.is_temporary);
  if (kept.length === 0) {
    kept.push({ id: 'first', name: FIRST_NAME, source: CUSTOM_COLORS, colors: correctedPaletteColors(olderColors), is_temporary: false });
  }
  const all = [...kept, ...corrected.filter(combination => combination.is_temporary).slice(0, 1)];
  const isKnown = all.some(({ id }) => id === combination_id);
  const choice = { combinations: all, combination_id: isKnown ? combination_id as string : all[0].id };
  return typeof olderSource === 'string' && olderSource !== CUSTOM_COLORS ? withKept(withSource(choice, FIRST_NAME, olderSource)) : choice;
}
