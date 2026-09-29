export const sources = ['usda', 'cnf', 'off', 'custom', 'recipe', 'import'] as const;
export type Source = typeof sources[number];
export const sourceLabels: Record<Source, string> = {
  usda: 'USDA', cnf: 'CNF', off: 'Open Food Facts', custom: 'Custom', recipe: 'Recipes', import: 'Imported'
};
const key = 'food-source-preferences-v1';
const isSource = (value: unknown): value is Source =>
  typeof value === 'string' && (sources as readonly string[]).includes(value);
export function readSources(): { order: Source[]; enabled: Source[] } {
  if (typeof localStorage === 'undefined') return { order: [...sources], enabled: [...sources] };
  try {
    const saved: { order?: unknown; enabled?: unknown } = JSON.parse(localStorage.getItem(key) || '{}');
    const savedOrder: Source[] = Array.isArray(saved.order) ? saved.order.filter(isSource) : [];
    const order: Source[] = [...new Set(savedOrder), ...sources.filter((s) => !savedOrder.includes(s))];
    const enabled: Source[] = Array.isArray(saved.enabled) ? saved.enabled.filter(isSource) : [...sources];
    return { order, enabled };
  } catch { return { order: [...sources], enabled: [...sources] }; }
}
export function saveSources(order: Source[], enabled: Source[]) {
  localStorage.setItem(key, JSON.stringify({ order, enabled }));
}
export function sortFoods<T extends { source: string }>(foods: T[], order: Source[]): T[] {
  return [...foods].sort((a, b) => order.indexOf(a.source as Source) - order.indexOf(b.source as Source));
}
