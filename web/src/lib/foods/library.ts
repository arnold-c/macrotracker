import type { Food } from './food-search';
export const categories = [
  { source: 'recipe', label: 'Recipes', create: '/recipe' },
  { source: 'custom', label: 'Custom foods', create: '/custom-food' },
  { source: 'import', label: 'Imported foods', create: null },
] as const;
/** A Library overview row: serving macros, diary usage and search exclusion. */
export type LibraryFood = Food & {
  usage_count: number;
  last_used_date: string | null;
  hidden_from_search: boolean;
  serving: {
    label: string;
    grams: number;
    nutrients: Record<string, number>;
  };
};
export function filterLibraryFoods<T extends Pick<Food, 'name' | 'brand'>>(
  foods: T[],
  query: string,
): T[] {
  const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return foods.filter((food) => {
    const text = `${food.name} ${food.brand ?? ''}`.toLowerCase();
    return terms.every((term) => text.includes(term));
  });
}
/** Keep ignored definitions accessible without cluttering the active list. */
export function partitionLibraryFoods<T extends { hidden_from_search: boolean }>(
  foods: T[],
): { active: T[]; ignored: T[] } {
  return {
    active: foods.filter((food) => !food.hidden_from_search),
    ignored: foods.filter((food) => food.hidden_from_search),
  };
}

export type BulkAction = 'convert' | 'delete' | 'hide' | 'restore';

export function bulkActionConfirmation(action: BulkAction, count: number): string {
  const items = `${count} selected ${count === 1 ? 'item' : 'items'}`;
  if (action === 'convert')
    return `Convert ${items} to custom foods? They will move out of Imported foods and the import search source. Nutrition, servings and diary history will be preserved.`;
  if (action === 'delete')
    return `Delete ${items} from your library and future searches? Existing diary entries and nutrition snapshots will be preserved.`;
  if (action === 'restore')
    return `Undo Ignore for ${items}? They will return to the main list and future name searches. Other ignored foods will remain ignored.`;
  return `Ignore ${items} in future name searches? They will stay in your library, and diary history and barcode matches will be preserved. Restore hidden suggestions in food search to undo this.`;
}

export function libraryUsageLabel(food: {
  usage_count: number;
  last_used_date: string | null;
}): string {
  const count = food.usage_count;
  return `Used ${count} ${count === 1 ? 'time' : 'times'} · ${food.last_used_date ? `Last used: ${food.last_used_date}` : 'Never logged'}`;
}

/** Confirms a single-food Ignore or Undo Ignore in a Library list. */
export function searchVisibilityNotice(name: string, restoring: boolean): string {
  return restoring
    ? `${name} restored to the main list and future searches.`
    : `${name} ignored in future searches. Use Undo Ignore in Ignored items to restore it.`;
}

const databaseSources: Record<string, string> = {
  cnf: 'Canadian Nutrient File',
  usda: 'USDA FoodData Central',
  off: 'Open Food Facts',
};
/** Reference catalogue provenance for logged database foods. */
export function databaseSourceLabel(source: string): string {
  return databaseSources[source] ?? source.toUpperCase();
}

export function toggleLibraryView(expandedIds: string[], id: string): string[] {
  return expandedIds.includes(id)
    ? expandedIds.filter((value) => value !== id)
    : [...expandedIds, id];
}
export interface StagedItem {
  id: string;
  food_id: string | null;
  category: string;
  name: string;
  payload: string;
  state: 'pending' | 'running' | 'needs_review';
  error: string;
}
export function attentionCount(items: StagedItem[], source: string) {
  return items.filter(
    (item) => item.category === source && item.state === 'needs_review',
  ).length;
}
export function editLink(food: Pick<Food, 'id' | 'source'>) {
  return `${food.source === 'recipe' ? '/recipe' : '/custom-food'}?edit=${encodeURIComponent(food.id)}`;
}
export interface StagedRow {
  name: string;
  grams: number | null;
  servings: number;
  ingredients: string;
  nutrients: Record<string, number>;
}
export function stagedRow(item: StagedItem): StagedRow {
  try {
    const row = JSON.parse(item.payload);
    return {
      name: row.name ?? item.name,
      grams: row.grams ?? null,
      servings: row.servings ?? 1,
      ingredients: row.ingredients ?? '',
      nutrients: row.nutrients ?? {},
    };
  } catch {
    return {
      name: item.name,
      grams: null,
      servings: 1,
      ingredients: '',
      nutrients: {},
    };
  }
}
export function stagedMass(item: StagedItem): {
  grams: number | null;
  servings: number;
} {
  try {
    const row = JSON.parse(item.payload);
    return { grams: row.grams, servings: row.servings };
  } catch {
    return { grams: null, servings: 1 };
  }
}
