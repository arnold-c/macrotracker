export const sources = ['usda', 'cnf', 'off', 'custom', 'recipe', 'import'] as const;
export type Source = typeof sources[number];
export const sourceLabels: Record<Source, string> = {
  usda: 'USDA', cnf: 'CNF', off: 'Open Food Facts', custom: 'Custom', recipe: 'Recipes', import: 'Imported'
};
const key = 'food-source-preferences-v1';
export function readSources(): { order: Source[]; enabled: Source[] } {
  if (typeof localStorage === 'undefined') return { order: [...sources], enabled: [...sources] };
  try {
    const saved = JSON.parse(localStorage.getItem(key) || '{}');
    const order: Source[] = [...new Set((saved.order || []).filter((s: Source) => sources.includes(s))),
      ...sources.filter((s) => !saved.order?.includes(s))];
    const enabled: Source[] = Array.isArray(saved.enabled)
      ? saved.enabled.filter((s: Source) => sources.includes(s)) : [...sources];
    return { order, enabled };
  } catch { return { order: [...sources], enabled: [...sources] }; }
}
export function saveSources(order: Source[], enabled: Source[]) {
  localStorage.setItem(key, JSON.stringify({ order, enabled }));
}
export function sortFoods<T extends { source: string }>(foods: T[], order: Source[]): T[] {
  return [...foods].sort((a, b) => order.indexOf(a.source as Source) - order.indexOf(b.source as Source));
}
