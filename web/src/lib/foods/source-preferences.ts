export const sources = [
  'custom',
  'recipe',
  'import',
  'usda',
  'cnf',
  'off',
] as const;
export type Source = (typeof sources)[number];
export const sourceLabels: Record<Source, string> = {
  usda: 'USDA',
  cnf: 'CNF',
  off: 'Open Food Facts',
  custom: 'Custom',
  recipe: 'Recipes',
  import: 'Imported',
};
const key = 'food-source-preferences-v1';
const isSource = (value: unknown): value is Source =>
  typeof value === 'string' && (sources as readonly string[]).includes(value);
export function readSources(): { order: Source[]; enabled: Source[] } {
  if (typeof localStorage === 'undefined')
    return { order: [...sources], enabled: [...sources] };
  try {
    const saved: { order?: unknown; enabled?: unknown } = JSON.parse(
      localStorage.getItem(key) || '{}',
    );
    const savedOrder: Source[] = Array.isArray(saved.order)
      ? saved.order.filter(isSource)
      : [];
    const order: Source[] = [
      ...new Set(savedOrder),
      ...sources.filter((s) => !savedOrder.includes(s)),
    ];
    const enabled: Source[] = Array.isArray(saved.enabled)
      ? saved.enabled.filter(isSource)
      : [...sources];
    return { order, enabled };
  } catch {
    return { order: [...sources], enabled: [...sources] };
  }
}
export function saveSources(order: Source[], enabled: Source[]) {
  localStorage.setItem(key, JSON.stringify({ order, enabled }));
}
const foldedKey = 'food-search-folded-v1';
/** Search result sections (sources, previously logged, favourites…) the
 * user has folded, remembered across searches and visits. */
export function readFolded(): string[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(foldedKey) || '[]');
    return Array.isArray(saved)
      ? saved.filter((group): group is string => typeof group === 'string')
      : [];
  } catch {
    return [];
  }
}
export function saveFolded(folded: string[]) {
  localStorage.setItem(foldedKey, JSON.stringify(folded));
}
/** `folded` with `group` folded or unfolded; unchanged if already so. */
export function withFolded(
  folded: string[],
  group: string,
  fold: boolean,
): string[] {
  if (folded.includes(group) === fold) return folded;
  return fold ? [...folded, group] : folded.filter((item) => item !== group);
}
export function moveSource(
  order: Source[],
  source: Source,
  direction: -1 | 1,
): Source[] {
  const index = order.indexOf(source);
  const target = index + direction;
  if (index < 0 || target < 0 || target >= order.length) return order;
  const next = [...order];
  [next[index], next[target]] = [next[target], next[index]];
  return next;
}
export function sortFoods<T extends { source: string }>(
  foods: T[],
  order: Source[],
): T[] {
  return [...foods].sort(
    (a, b) =>
      order.indexOf(a.source as Source) - order.indexOf(b.source as Source),
  );
}
