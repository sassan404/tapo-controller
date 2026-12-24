import type { SegmentColor } from '../segmentAnimation';
import { correctedPaletteColors } from './paletteColors';

/** New ones stop here. A look can still bring its own colors, so that none are ever lost. */
export const MAXIMUM_COMBINATIONS = 12;
export const LONGEST_COMBINATION_NAME = 40;
/** How far the colors of a new combination are turned from the chosen one, so that both look different. */
const NEW_HUE_TURN = 45;

/** One of the palettes under My colors. */
export interface ColorCombination {
  /** Stays the same when the name or the colors change, so that other settings can refer to it. */
  id: string;
  name: string;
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

function withAdded({ combinations }: CombinationChoice, name: string, colors: SegmentColor[]): CombinationChoice {
  const added = { id: crypto.randomUUID(), name: freeName(name, combinations), colors: colors.map(color => ({ ...color })) };
  return { combinations: [...combinations, added], combination_id: added.id };
}

export function withNewCombination(choice: CombinationChoice): CombinationChoice {
  const colors = chosenCombination(choice).colors.map(color => (
    'color_temp' in color ? color : { ...color, hue: (color.hue + NEW_HUE_TURN) % 360 }
  ));
  return withAdded(choice, 'My colors', colors);
}

export function withDuplicate(choice: CombinationChoice): CombinationChoice {
  const chosen = chosenCombination(choice);
  return withAdded(choice, combinationName(chosen), chosen.colors);
}

/** Changes the chosen one. */
export function withChanged(choice: CombinationChoice, changed: Partial<Pick<ColorCombination, 'name' | 'colors'>>): CombinationChoice {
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
  const isSame = (combination: ColorCombination) => JSON.stringify(combination.colors) === text;
  const chosen = chosenCombination(choice);
  if (isSame(chosen)) return { combinations: choice.combinations, combination_id: chosen.id };
  const same = choice.combinations.find(isSame);
  return same ? { combinations: choice.combinations, combination_id: same.id } : withAdded(choice, name, colors);
}

/** Older choices had a single palette, which becomes the first combination. */
export function correctedCombinations(combinations: unknown, combination_id: unknown, olderColors: unknown): CombinationChoice {
  const corrected: ColorCombination[] = [];
  for (const combination of Array.isArray(combinations) ? combinations : []) {
    if (typeof combination !== 'object' || combination === null) continue;
    const { id, name, colors } = combination as Record<string, unknown>;
    if (typeof id !== 'string' || id === '' || corrected.some(other => other.id === id)) continue;
    corrected.push({
      id,
      name: typeof name === 'string' ? name.slice(0, LONGEST_COMBINATION_NAME) : '',
      colors: correctedPaletteColors(colors),
    });
  }
  if (corrected.length === 0) corrected.push({ id: 'first', name: 'My colors', colors: correctedPaletteColors(olderColors) });
  const isKnown = corrected.some(({ id }) => id === combination_id);
  return { combinations: corrected, combination_id: isKnown ? combination_id as string : corrected[0].id };
}
