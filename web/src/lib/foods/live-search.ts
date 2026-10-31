import type { Food, Results } from './food-search';

/** Search results and the trimmed text they were fetched for. */
export interface SearchPart {
  text: string;
  results: Results;
}

type Group = 'custom' | 'common' | 'branded';
const groups: Group[] = ['custom', 'common', 'branded'];

/** Words split and folded like the server's full-text search, ignoring
 * case and diacritics. */
export function searchWords(text: string): string[] {
  return text
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);
}

/** Whether every search word starts a word of the food's name or brand. */
export function matchesText(food: Food, text: string): boolean {
  const words = searchWords(`${food.name} ${food.brand ?? ''}`);
  return searchWords(text).every((term) =>
    words.some((word) => word.startsWith(term)),
  );
}

/** Fresh results as fetched; earlier text's results narrowed locally. */
function current(part: SearchPart | null, text: string): Results | null {
  if (!part || part.text === text) return part?.results ?? null;
  const narrowed = { ...part.results };
  for (const group of groups)
    narrowed[group] = part.results[group].filter((food) =>
      matchesText(food, text),
    );
  return narrowed;
}

/** What to show while typing: personal foods first, then catalogue foods
 * not already listed. Results fetched for earlier text stay visible, narrowed
 * to the current text, until fresh results replace them. Foods that matched
 * only an alias drop out until then. */
export function liveResults(
  text: string,
  personal: SearchPart | null,
  catalogue: SearchPart | null,
): Results | null {
  const mine = current(personal, text);
  const shared = current(catalogue, text);
  if (!mine && !shared) return null;
  const listed = new Set(
    groups.flatMap((group) => mine?.[group] ?? []).map((food) => food.id),
  );
  const merged = (group: Group) => [
    ...(mine?.[group] ?? []),
    ...(shared?.[group] ?? []).filter((food) => !listed.has(food.id)),
  ];
  return {
    custom: merged('custom'),
    common: merged('common'),
    branded: merged('branded'),
    usage: { ...shared?.usage, ...mine?.usage },
    macros: { ...shared?.macros, ...mine?.macros },
  };
}
