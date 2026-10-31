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

/** Typos allowed in a search word of this length, as on the server. */
function typoBudget(length: number): number {
  return length < 5 ? 0 : length < 9 ? 1 : 2;
}

/** Fewest single-letter edits (insert, delete, substitute or swap
 * neighbours) turning `term` into some prefix of `word`. */
function prefixTypos(term: string, word: string): number {
  const target = [...word].slice(0, [...term].length + 2);
  const source = [...term];
  let before: number[] = [];
  let previous = target.map((_, j) => j + 1);
  previous.unshift(0);
  for (let i = 1; i <= source.length; i++) {
    const current = [i];
    for (let j = 1; j <= target.length; j++) {
      current[j] = Math.min(
        previous[j - 1] + (source[i - 1] === target[j - 1] ? 0 : 1),
        previous[j] + 1,
        current[j - 1] + 1,
      );
      if (
        i > 1 &&
        j > 1 &&
        source[i - 1] === target[j - 2] &&
        source[i - 2] === target[j - 1]
      )
        current[j] = Math.min(current[j], before[j - 2] + 1);
    }
    [before, previous] = [previous, current];
  }
  return Math.min(...previous);
}

/** Whether `term` starts `word`, or could be a typo of its start: words
 * of five or more letters sharing the first letter allow one typo, nine
 * or more allow two. */
function matchesWord(term: string, word: string): boolean {
  if (word.startsWith(term)) return true;
  const budget = typoBudget([...term].length);
  return budget > 0 && term[0] === word[0] && prefixTypos(term, word) <= budget;
}

/** Whether every search word starts (or is a likely typo of the start of)
 * a word of the food's name or brand. */
export function matchesText(food: Food, text: string): boolean {
  const words = searchWords(`${food.name} ${food.brand ?? ''}`);
  return searchWords(text).every((term) =>
    words.some((word) => matchesWord(term, word)),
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
