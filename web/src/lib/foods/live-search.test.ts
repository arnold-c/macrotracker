import { describe, expect, it } from 'vitest';
import type { Food, Results } from './food-search';
import {
  liveResults,
  matchesText,
  searchWords,
  type SearchPart,
} from './live-search';

const food = (
  id: string,
  name: string,
  source = 'cnf',
  brand: string | null = null,
): Food => ({ id, name, brand, source });
const part = (text: string, results: Partial<Results>): SearchPart => ({
  text,
  results: { custom: [], common: [], branded: [], ...results },
});
const ids = (results: Results | null) =>
  results &&
  [...results.custom, ...results.common, ...results.branded].map(
    (item) => item.id,
  );

describe('live food search', () => {
  it('splits and folds words like the server search', () => {
    expect(searchWords('Crème brûlée, 2% (FAT)')).toEqual([
      'creme',
      'brulee',
      '2',
      'fat',
    ]);
    expect(searchWords(' -- ')).toEqual([]);
  });

  it('matches every search word as a prefix of a name or brand word', () => {
    const brulee = food('brulee', 'Crème brûlée', 'custom', 'Maison Côté');
    for (const text of ['creme', 'CRÈME BRU', 'maison creme', 'cote'])
      expect(matchesText(brulee, text), text).toBe(true);
    for (const text of ['reme', 'creme pie'])
      expect(matchesText(brulee, text), text).toBe(false);
  });

  it('tolerates typos in longer words like the server search', () => {
    const chicken = food('breast', 'Chicken breast');
    for (const text of ['chiken', 'chikcen brest', 'chickn', 'chicken breats'])
      expect(matchesText(chicken, text), text).toBe(true);
    for (const text of ['chkn', 'hicken', 'chockn', 'chiken brust'])
      expect(matchesText(chicken, text), text).toBe(false);
    expect(matchesText(food('m', 'Mozzarella'), 'mozarelal')).toBe(true);
    expect(matchesText(food('m', 'Mozzarella'), 'mozarela')).toBe(false);
  });

  it('shows nothing until either search has answered', () => {
    expect(liveResults('ban', null, null)).toBeNull();
  });

  it('lists personal foods first and catalogue foods only once', () => {
    const personal = part('ban', {
      custom: [food('smoothie', 'Banana smoothie', 'custom')],
      common: [food('raw', 'Banana, raw')],
      usage: { raw: [3, 1, '2026-01-01T12:00:00Z'] },
      macros: { raw: [{ key: 'energy', amount_per_100g: 89 }] },
    });
    const catalogue = part('ban', {
      common: [food('raw', 'Banana, raw'), food('ripe', 'Banana, ripe', 'usda')],
      branded: [food('chips', 'Banana chips', 'off')],
      usage: {},
      macros: { ripe: [{ key: 'fat', amount_per_100g: 0.3 }] },
    });
    const shown = liveResults('ban', personal, catalogue);
    expect(ids(shown)).toEqual(['smoothie', 'raw', 'ripe', 'chips']);
    expect(shown?.usage).toEqual({ raw: [3, 1, '2026-01-01T12:00:00Z'] });
    expect(Object.keys(shown?.macros ?? {}).sort()).toEqual(['raw', 'ripe']);
    expect(ids(liveResults('ban', null, catalogue))).toEqual([
      'raw',
      'ripe',
      'chips',
    ]);
  });

  it('narrows results for earlier text until fresh results arrive', () => {
    const personal = part('b', {
      common: [food('raw', 'Banana, raw'), food('bread', 'Bread, white')],
    });
    const catalogue = part('ba', {
      common: [food('ripe', 'Banana, ripe', 'usda'), food('bagel', 'Bagel')],
      branded: [food('bar', 'Protein bar', 'off', 'Banana Co')],
    });
    expect(ids(liveResults('bana', personal, catalogue))).toEqual([
      'raw',
      'ripe',
      'bar',
    ]);
    const fresh = part('bana', { common: [food('alias', 'Plantain')] });
    expect(ids(liveResults('bana', fresh, catalogue))).toEqual([
      'alias',
      'ripe',
      'bar',
    ]);
  });
});
