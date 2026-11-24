import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import FoodSearch from './FoodSearch.svelte';
import source from './FoodSearch.svelte?raw';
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

  it('stacks the + above the favourite and hide buttons on mobile', () => {
    const body = search({ onQueue: () => {} });
    const actions = body.split('food-search-actions')[1];
    const queue = actions.indexOf('aria-label="Queue Oats"');
    expect(queue).toBeGreaterThan(-1);
    expect(queue).toBeLessThan(actions.indexOf('favourites'));
    expect(queue).toBeLessThan(actions.indexOf('Hide Oats'));
    const mobile = source.split('@media (max-width: 899.98px)')[1];
    expect(mobile).toContain('grid-auto-flow: row;');
    expect(source).toContain(':global(.queue-button) {\n    grid-row: span 2;');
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

describe('the search box between queued foods', () => {
  it('selects the old text on the next tap after queuing with +', () => {
    const queue = source.split('async function queueResult(')[1];
    expect(queue).toContain('await onQueue?.(food);\n    selectOnTap = true;');
    expect(source).toContain('onQueue={() => queueResult(food)}');
    expect(source).toContain('onclick={tapSearch}');
    expect(source).toContain('searchField?.setSelectionRange(0, query.length)');
    // Typing or clearing first means the tap is just a tap.
    expect(source.split('function typed()')[1]).toContain(
      'selectOnTap = false;',
    );
  });

  it('draws its own clear button so phones get one too', () => {
    expect(search({})).toContain('aria-label="Clear search"');
    expect(search({ query: '' })).not.toContain('aria-label="Clear search"');
    expect(source).toContain('::-webkit-search-cancel-button');
    const clear = source.split('function clearSearch()')[1];
    expect(clear).toContain("query = '';");
    expect(clear).toContain('search();');
    expect(clear).toContain('searchField?.focus();');
  });

  it('keeps the box labelled now that the clear button sits beside it', () => {
    const body = search({});
    const id = body.match(/<label for="([^"]+)">Search foods<\/label>/)?.[1];
    expect(id).toBeTruthy();
    expect(body).toContain(`id="${id}"`);
  });
});
