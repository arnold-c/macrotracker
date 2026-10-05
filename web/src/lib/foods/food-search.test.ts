import { describe, expect, it } from 'vitest';
import { searchGroupFoods, type Results } from './food-search';

const results: Results = {
  custom: [{ id: 'custom', name: 'Apple', brand: null, source: 'custom' }],
  common: [{ id: 'common', name: 'Apple', brand: null, source: 'cnf' }],
  branded: [{ id: 'branded', name: 'Apple', brand: null, source: 'off' }],
};
const sources = ['custom', 'cnf', 'off'];
const used = ['custom', 'common', 'branded'];
const ids = (foods: ReturnType<typeof searchGroupFoods>) => foods.map((food) => food.id);

describe('search groups', () => {
  it('hides suggestions in every group even when used, favourite or recommended', () => {
    for (const group of ['used', 'recommended', 'favorites', ...sources]) {
      expect(searchGroupFoods(results, group, sources, used, used, 'custom', used)).toEqual([]);
    }
    expect(ids(searchGroupFoods(results, 'cnf', sources, [], [], null, ['custom']))).toEqual(['common']);
  });
  it('promotes diary foods across sources without duplicates', () => {
    const groups = ['used', 'recommended', 'favorites', ...sources];
    expect(groups.map((group) => ids(searchGroupFoods(results, group, sources,
      ['common', 'branded'], ['custom'], 'branded'))))
      .toEqual([['common', 'branded'], [], ['custom'], [], [], []]);
  });
  it('ranks favourites, meal-time frequency, total frequency, then recency', () => {
    const ranked: Results = { ...results, usage: {
      custom: [100, 0, '2026-10-01T00:00:00Z'],
      common: [10, 2, '2026-10-02T00:00:00Z'],
      branded: [2, 3, '2026-10-03T00:00:00Z'],
    } };
    const rank = (favorites: string[] = []) => ids(searchGroupFoods(ranked, 'used', sources, used, favorites, null));
    expect(rank()).toEqual(['branded', 'common', 'custom']);
    expect(rank(['custom'])).toEqual(['custom', 'branded', 'common']);
    ranked.usage!.branded[1] = 2;
    expect(rank()).toEqual(['common', 'branded', 'custom']);
    ranked.usage!.branded[0] = 10;
    expect(rank()).toEqual(['branded', 'common', 'custom']);
  });
  it('respects disabled sources and retains unused source groups', () => {
    expect(searchGroupFoods(results, 'used', ['custom'], ['branded'], [], null)).toEqual([]);
    expect(ids(searchGroupFoods(results, 'off', sources, [], [], null))).toEqual(['branded']);
  });
});
