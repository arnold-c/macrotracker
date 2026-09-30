import type { Food } from './food-search';
export const categories = [
  { source: 'recipe', label: 'Recipes', create: '/recipe' },
  { source: 'custom', label: 'Custom foods', create: '/custom-food' },
  { source: 'import', label: 'Imported foods', create: null }
] as const;
export interface StagedItem {
  id: string; food_id: string | null; category: string; name: string;
  payload: string; state: 'pending' | 'running' | 'needs_review'; error: string;
}
export function attentionCount(items: StagedItem[], source: string) {
  return items.filter((item) => item.category === source && item.state === 'needs_review').length;
}
export function editLink(food: Pick<Food, 'id' | 'source'>) {
  return `${food.source === 'recipe' ? '/recipe' : '/custom-food'}?edit=${encodeURIComponent(food.id)}`;
}
export function stagedMass(item: StagedItem): { grams: number | null; servings: number } {
  try { const row = JSON.parse(item.payload); return { grams: row.grams, servings: row.servings }; }
  catch { return { grams: null, servings: 1 }; }
}
