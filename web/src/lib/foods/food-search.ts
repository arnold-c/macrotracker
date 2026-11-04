import type { NutrientPer100g } from './nutrition';

export interface Food {
  id: string;
  name: string;
  brand: string | null;
  source: string;
}
export interface Results {
  custom: Food[];
  common: Food[];
  branded: Food[];
  usage?: Record<string, [count: number, nearTime: number, lastUsed: string | null]>;
  /** Per-100 g core macros from searches; absent for barcode matches. */
  macros?: Record<string, NutrientPer100g[]>;
}

/** Search actions a page may place in its own pinned header. */
export interface SearchTools {
  classify: (() => void) | null;
  classifying: boolean;
}

/** Previously logged foods precede every source and appear only once. */
export function searchGroupFoods(
  results: Results,
  group: string,
  enabled: readonly string[],
  used: readonly string[],
  favorites: readonly string[],
  recommendation: string | null,
  hidden: readonly string[] = [],
): Food[] {
  const foods = [...results.custom, ...results.common, ...results.branded].filter(
    (food) => {
      if (!enabled.includes(food.source) || hidden.includes(food.id)) return false;
      if (used.includes(food.id)) return group === 'used';
      if (food.id === recommendation) return group === 'recommended';
      if (favorites.includes(food.id)) return group === 'favorites';
      return food.source === group;
    },
  );
  if (group === 'used')
    foods.sort((a, b) => {
      const left = results.usage?.[a.id] ?? [0, 0, null];
      const right = results.usage?.[b.id] ?? [0, 0, null];
      return (
        Number(favorites.includes(b.id)) - Number(favorites.includes(a.id)) ||
        right[1] - left[1] ||
        right[0] - left[0] ||
        (right[2] ?? '').localeCompare(left[2] ?? '')
      );
    });
  return foods;
}

export function preferredBarcodeMatch<T extends { source: string }>(
  matches: T[],
): T | undefined {
  return (
    matches.find((food) => food.source === 'custom') ??
    (matches.length === 1 ? matches[0] : undefined)
  );
}
