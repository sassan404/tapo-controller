import type { SegmentColor } from '../segmentAnimation';
import { CUSTOM_COLORS } from './colorSets';
import { correctedPaletteColors } from './paletteColors';

/** New ones stop here. A look can still bring its own colors, so that none are ever lost. */
export const MAXIMUM_COMBINATIONS = 12;
export const LONGEST_COMBINATION_NAME = 40;
/** How far the colors of a new combination are turned from the chosen one, so that both look different. */
const NEW_HUE_TURN = 45;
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
}

/** There is always at least one, and one of them is chosen. */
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

function withAdded({ combinations }: CombinationChoice, name: string, source: string, colors: SegmentColor[]): CombinationChoice {
  const added = { id: crypto.randomUUID(), name: freeName(name, combinations), source, colors: colors.map(color => ({ ...color })) };
  return { combinations: [...combinations, added], combination_id: added.id };
}

export function withNewCombination(choice: CombinationChoice): CombinationChoice {
  const colors = chosenCombination(choice).colors.map(color => (
    'color_temp' in color ? color : { ...color, hue: (color.hue + NEW_HUE_TURN) % 360 }
  ));
  return withAdded(choice, FIRST_NAME, CUSTOM_COLORS, colors);
}

export function withDuplicate(choice: CombinationChoice): CombinationChoice {
  const chosen = chosenCombination(choice);
  return withAdded(choice, combinationName(chosen), chosen.source, chosen.colors);
}

/** Changes the chosen one. */
export function withChanged(choice: CombinationChoice, changed: Partial<Pick<ColorCombination, 'name' | 'source' | 'colors'>>): CombinationChoice {
  const { id: combination_id } = chosenCombination(choice);
  return {
    combinations: choice.combinations.map(combination => (combination.id === combination_id ? { ...combination, ...changed } : combination)),
    combination_id,
  };
}

/** Removes the chosen one and chooses its neighbor. The last one stays. */
export function withoutChosen(choice: CombinationChoice): CombinationChoice {
  if (choice.combinations.length <= 1) return choice;
  const index = choice.combinations.indexOf(chosenCombination(choice));
  const combinations = choice.combinations.filter((_, other) => other !== index);
  return { combinations, combination_id: combinations[Math.min(index, combinations.length - 1)].id };
}

/** Chooses the combination with these colors, and adds it if there is none. The others stay as they are. */
export function withColorsOfLook(choice: CombinationChoice, name: string, colors: SegmentColor[]): CombinationChoice {
  const text = JSON.stringify(colors);
  const isSame = (combination: ColorCombination) => combination.source === CUSTOM_COLORS && JSON.stringify(combination.colors) === text;
  const chosen = chosenCombination(choice);
  if (isSame(chosen)) return { combinations: choice.combinations, combination_id: chosen.id };
  const same = choice.combinations.find(isSame);
  return same ? { combinations: choice.combinations, combination_id: same.id } : withAdded(choice, name, CUSTOM_COLORS, colors);
}

/** Chooses a combination with these ready-made colors, and adds it if there is none. */
export function withSource(choice: CombinationChoice, name: string, source: string): CombinationChoice {
  const chosen = chosenCombination(choice);
  const same = chosen.source === source ? chosen : choice.combinations.find(combination => combination.source === source);
  return same ? { combinations: choice.combinations, combination_id: same.id } : withAdded(choice, name, source, chosen.colors);
}

/** As they were stored. Older choices had one palette, or several, and one source for all of them. */
export function correctedCombinations({ combinations, combination_id, colors: olderSource, custom_colors: olderColors }: Record<string, unknown>): CombinationChoice {
  const corrected: ColorCombination[] = [];
  for (const combination of Array.isArray(combinations) ? combinations : []) {
    if (typeof combination !== 'object' || combination === null) continue;
    const { id, name, source, colors } = combination as Record<string, unknown>;
    if (typeof id !== 'string' || id === '' || corrected.some(other => other.id === id)) continue;
    const isOlder = typeof source !== 'string' || source === '';
    const kept = typeof name === 'string' ? name.slice(0, LONGEST_COMBINATION_NAME) : '';
    corrected.push({
      id,
      // My colors is now what a combination uses, so it would be a confusing name
      name: isOlder ? kept.replace(/^My colors(?=$| \d+$)/, FIRST_NAME) : kept,
      source: isOlder ? CUSTOM_COLORS : source,
      colors: correctedPaletteColors(colors),
    });
  }
  if (corrected.length === 0) corrected.push({ id: 'first', name: FIRST_NAME, source: CUSTOM_COLORS, colors: correctedPaletteColors(olderColors) });
  const isKnown = corrected.some(({ id }) => id === combination_id);
  const choice = { combinations: corrected, combination_id: isKnown ? combination_id as string : corrected[0].id };
  return typeof olderSource === 'string' && olderSource !== CUSTOM_COLORS ? withSource(choice, FIRST_NAME, olderSource) : choice;
}
