import { describe, expect, it } from 'vitest';
import {
  attentionCount,
  editLink,
  filterLibraryFoods,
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
