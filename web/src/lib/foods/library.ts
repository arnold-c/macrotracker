import type { Food } from './food-search';
export const categories = [
  { source: 'recipe', label: 'Recipes', create: '/recipe' },
  { source: 'custom', label: 'Custom foods', create: '/custom-food' },
  { source: 'import', label: 'Imported foods', create: null },
] as const;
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
