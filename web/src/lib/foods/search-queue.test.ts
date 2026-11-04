import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import FoodSearch from './FoodSearch.svelte';
import foodsPage from '../../routes/foods/+page.svelte?raw';
import type { Results } from './food-search';

const results: Results = {
  custom: [{ id: 'oats', name: 'Oats', brand: null, source: 'custom' }],
  common: [],
  branded: [],
  macros: {},
};
const search = (props: Record<string, unknown>) =>
  render(FoodSearch, {
    props: { query: 'oats', results, onSelect: () => {}, ...props },
  }).body;

describe('queuing straight from search results', () => {
  it('adds a + to each result only where queuing is offered', () => {
    expect(search({ onQueue: () => {} })).toContain('aria-label="Queue Oats"');
    expect(search({})).not.toContain('aria-label="Queue Oats"');
  });

  it('adds a + to barcode matches too', () => {
    expect(search({ onQueue: () => {}, barcode: true })).toContain(
      'aria-label="Queue Oats"',
    );
  });

  it('queues search results at the amount their detail view offers, never when replacing', () => {
    expect(foodsPage).toContain(
      'onQueue={replaceId ? undefined : (food) => quickQueue(food)}',
    );
    const quickQueue = foodsPage
      .split('async function quickQueue')[1]
      .split('\n  }\n')[0];
    expect(quickQueue).toContain(
      'offer ?? (await loadFoodDetail(food.id, { time }))',
    );
    expect(quickQueue).toContain('offeredAmount(chosen)');
    // Opening a food offers the same amount.
    expect(foodsPage).toContain('const initial = offeredAmount(found);');
  });
});
