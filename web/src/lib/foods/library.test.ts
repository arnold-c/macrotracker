import { describe, expect, it } from 'vitest';
import {
  attentionCount,
  editLink,
  filterLibraryFoods,
  partitionLibraryFoods,
  stagedMass,
  type StagedItem,
} from './library';

describe('library search', () => {
  const foods = [
    { name: 'Chicken Soup', brand: null },
    { name: 'Greek Yogurt', brand: 'Liberté' },
    { name: 'Tomato Soup', brand: 'Acme' },
  ];
  it('shows all items for an empty or whitespace-only query', () => {
    expect(filterLibraryFoods(foods, '')).toEqual(foods);
    expect(filterLibraryFoods(foods, '   ')).toEqual(foods);
  });
  it('matches partial names and brands without case sensitivity', () => {
    expect(filterLibraryFoods(foods, 'SOUP')).toEqual([foods[0], foods[2]]);
    expect(filterLibraryFoods(foods, 'libert')).toEqual([foods[1]]);
  });
  it('matches every word regardless of order and ignores extra whitespace', () => {
    expect(filterLibraryFoods(foods, '  acme   tomato ')).toEqual([foods[2]]);
    expect(filterLibraryFoods(foods, 'chicken yogurt')).toEqual([]);
  });
  it('returns no results for an unmatched query', () => {
    expect(filterLibraryFoods(foods, 'pasta')).toEqual([]);
  });
});

describe('ignored library items', () => {
  const foods = [
    {
      id: 'bread', name: 'Bread', brand: null,
      hidden_from_search: false, usage_count: 3,
    },
    {
      id: 'soup', name: 'Soup', brand: 'Acme',
      hidden_from_search: true, usage_count: 7,
    },
    {
      id: 'yogurt', name: 'Yogurt', brand: 'Acme',
      hidden_from_search: false, usage_count: 0,
    },
    {
      id: 'butter', name: 'Butter', brand: null,
      hidden_from_search: true, usage_count: 1,
    },
  ];

  it('separates ignored items once while retaining their order and metadata', () => {
    const groups = partitionLibraryFoods(foods);
    expect(groups.active).toEqual([foods[0], foods[2]]);
    expect(groups.ignored).toEqual([foods[1], foods[3]]);
    expect(groups.ignored[0]).toBe(foods[1]);
    expect(foods).toHaveLength(4);
    expect(partitionLibraryFoods([])).toEqual({ active: [], ignored: [] });
  });

  it('moves freshly ignored items out of the main list and restored items back', () => {
    const ignored = foods.map((food) => ({ ...food, hidden_from_search: true }));
    expect(partitionLibraryFoods(ignored)).toEqual({ active: [], ignored });
    const restored = ignored.map((food) => ({
      ...food,
      hidden_from_search: false,
    }));
    expect(partitionLibraryFoods(restored)).toEqual({
      active: restored,
      ignored: [],
    });
  });

  it('filters names and brands in both sections without mixing ignored items into active results', () => {
    const groups = partitionLibraryFoods(foods);
    expect(filterLibraryFoods(groups.active, 'acme')).toEqual([foods[2]]);
    expect(filterLibraryFoods(groups.ignored, 'acme')).toEqual([foods[1]]);
    expect(filterLibraryFoods(groups.active, 'soup')).toEqual([]);
    expect(filterLibraryFoods(groups.ignored, 'soup')).toEqual([foods[1]]);
    expect(filterLibraryFoods(groups.ignored, 'missing')).toEqual([]);
  });
});

describe('user library import staging', () => {
  const item = (category: string, state: StagedItem['state']): StagedItem => ({
    id: category,
    food_id: null,
    category,
    name: 'Soup',
    payload: '{"grams":null,"servings":4}',
    state,
    error: 'Missing mass',
  });
  it('counts attention separately by category without counting queued work as failure', () => {
    const items = [
      item('recipe', 'needs_review'),
      item('recipe', 'pending'),
      item('recipe', 'running'),
      item('custom', 'needs_review'),
    ];
    expect(attentionCount(items, 'recipe')).toBe(1);
    expect(attentionCount(items, 'custom')).toBe(1);
    expect(attentionCount(items, 'import')).toBe(0);
  });
  it('opens actual recipe/custom editors and allows the same food editor for user imports', () => {
    expect(editLink({ id: 'a/b', source: 'recipe' })).toBe(
      '/recipe?edit=a%2Fb',
    );
    expect(editLink({ id: 'custom', source: 'custom' })).toBe(
      '/custom-food?edit=custom',
    );
    expect(editLink({ id: 'import', source: 'import' })).toBe(
      '/custom-food?edit=import',
    );
  });
  it('retains unknown masses rather than guessing', () => {
    expect(stagedMass(item('recipe', 'needs_review'))).toEqual({
      grams: null,
      servings: 4,
    });
  });
});
