import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import ShareItems from './ShareItems.svelte';
import { diaryShareItems, libraryShareItems } from './sharing';
import type { DiaryEntry } from '../api';

function entry(id: string, food: string, shareable: boolean): DiaryEntry {
  return {
    id,
    food_id: food,
    food_name: food,
    can_share: shareable,
    brand: null,
    portion_id: '1g',
    portion_name: '1 g',
    quantity: 10,
    grams: 10,
    eaten_at: '2026-01-01T12:00:00Z',
    local_date: '2026-01-01',
    time_zone: 'UTC',
    nutrients: [],
  };
}

describe('sharing selections', () => {
  it('shares only selected personal definitions and collapses repeated diary foods', () => {
    const entries = [
      entry('a', 'milk', true),
      entry('b', 'milk', true),
      entry('c', 'cnf', false),
      entry('d', 'soup', true),
    ];
    expect(diaryShareItems(entries, ['a', 'b', 'c'])).toEqual([
      { id: 'milk', name: 'milk' },
    ]);
    expect(diaryShareItems(entries, ['c'])).toEqual([]);
    expect(diaryShareItems(entries, [])).toEqual([]);
  });
  it('shares the actual entry-only variant, not the unmodified Library original', () => {
    expect(
      diaryShareItems(
        [
          {
            ...entry('a', 'variant', true),
            recipe_modified: true,
            is_recipe: true,
          },
        ],
        ['a'],
      ),
    ).toEqual([{ id: 'variant', name: 'variant' }]);
  });
  it('excludes reference and diary-only imported foods from Library selections', () => {
    const foods = ['recipe', 'custom', 'import', 'cnf', 'usda', 'off'].map(
      (source) => ({ id: source, name: source, source }),
    );
    expect(
      libraryShareItems(
        foods,
        foods.map((food) => food.id),
      ),
    ).toEqual([
      { id: 'recipe', name: 'recipe' },
      { id: 'custom', name: 'custom' },
    ]);
    expect(libraryShareItems(foods, ['custom'])).toEqual([
      { id: 'custom', name: 'custom' },
    ]);
  });
});

describe('sharing control', () => {
  it('uses a non-submitting accessible button and native modal dialog', () => {
    const { body } = render(ShareItems, {
      props: { items: [{ id: 'milk', name: 'Milk' }] },
    });
    expect(body).toContain('type="button"');
    expect(body).toContain('aria-haspopup="dialog"');
    expect(body).toContain('aria-label="Share selected foods and recipes"');
    expect(body).toContain('lucide-share-2');
    expect(body).toContain('<dialog');
    expect(body).not.toContain('disabled');
  });
  it('disables sharing for empty selections or when its parent is busy', () => {
    expect(render(ShareItems, { props: { items: [] } }).body).toContain(
      'disabled',
    );
    expect(
      render(ShareItems, {
        props: { items: [{ id: 'milk', name: 'Milk' }], disabled: true },
      }).body,
    ).toContain('disabled');
  });
});
