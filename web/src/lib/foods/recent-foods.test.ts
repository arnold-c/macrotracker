import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import RecentFoods from './RecentFoods.svelte';
import AddFoodActions from './AddFoodActions.svelte';
import {
  offeredAmount,
  recentGroups,
  servingMacros,
  servingSize,
  type RecentFood,
} from './recent-foods';
import { amountLabel } from './portions';
import { swipe } from '../ui/swipe';
import foodsPage from '../../routes/foods/+page.svelte?raw';

const portions = [
  { id: 'cup', name: '1 cup', grams: 80 },
  { id: '1g', name: '1 g', grams: 1 },
  { id: '1oz', name: '1 oz', grams: 28.35 },
];
const oats: RecentFood = {
  id: 'oats',
  name: 'Oats',
  brand: 'Mill',
  source: 'custom',
  near_time: true,
  portions,
  default_portion_id: 'cup',
  default_quantity: 1.5,
  macros: [
    { key: 'energy', amount_per_100g: 380 },
    { key: 'protein', amount_per_100g: 13 },
  ],
};
const tea: RecentFood = {
  ...oats,
  id: 'tea',
  name: 'Tea',
  brand: null,
  near_time: false,
  default_portion_id: '1g',
  default_quantity: 250,
};

describe('recent foods', () => {
  it('queues the amount the detail view would offer', () => {
    expect(offeredAmount(oats)).toEqual({ id: 'cup', quantity: 1.5 });
    expect(offeredAmount(tea)).toEqual({ id: '1g', quantity: 250 });
  });

  it('shows the offered serving with its mass', () => {
    expect(servingSize(oats)).toBe('1.5 × 1 cup · 120 g');
    expect(servingSize(tea)).toBe('250 g');
    expect(
      servingSize({ ...oats, default_portion_id: '1oz', default_quantity: 2 }),
    ).toBe('2 oz · 56.7 g');
  });

  it('shows main macros for the offered serving, unknown where unrecorded', () => {
    expect(servingMacros(oats)).toEqual({
      energy: 456,
      protein: 15.6,
      carbohydrate: undefined,
      fat: undefined,
    });
    const { body } = render(RecentFoods, {
      props: { foods: [oats], onSelect: () => {}, onQueue: () => {} },
    });
    expect(body).toContain('1.5 × 1 cup · 120 g');
    expect(body).toContain('<b>456</b>');
    expect(body).toContain('<b>16</b>');
    expect(body).toContain('<span class="sr-only">carbs</span>');
  });

  it('labels amounts as units or servings', () => {
    expect(amountLabel(portions[0], 1.5)).toBe('1.5 × 1 cup');
    expect(amountLabel(portions[1], 250)).toBe('250 g');
    expect(amountLabel(portions[2], 1 / 3)).toBe('0.33 oz');
    expect(amountLabel(undefined, 1)).toBe('1 × Choose a serving');
  });

  it('shows this time of day first, then the last three days', () => {
    expect(recentGroups([tea, oats]).map((group) => group.label)).toEqual([
      'Around this time',
      'Last 3 days',
    ]);
    expect(recentGroups([tea]).map((group) => group.label)).toEqual([
      'Last 3 days',
    ]);
    const { body } = render(RecentFoods, {
      props: { foods: [oats, tea], onSelect: () => {}, onQueue: () => {} },
    });
    expect(body.indexOf('Oats')).toBeLessThan(body.indexOf('Tea'));
    expect(body).toContain('aria-label="Queue 1.5 × 1 cup of Oats"');
    expect(body).toContain('aria-label="Queue 250 g of Tea"');
  });

  it('says when there is nothing recent', () => {
    const { body } = render(RecentFoods, {
      props: { foods: [], onSelect: () => {}, onQueue: () => {} },
    });
    expect(body).toContain('No foods logged in the last few days.');
  });

  it('switches to recent foods from the actions once foods are queued', () => {
    const props = {
      date: '2026-11-03',
      time: '08:30',
      queued: 1,
      onLog: () => {},
      onRecipe: () => {},
    };
    expect(render(AddFoodActions, { props }).body).not.toContain('Recent foods');
    const showing = (value: boolean) =>
      render(AddFoodActions, {
        props: { ...props, recent: { showing: value, toggle: () => {} } },
      }).body;
    expect(showing(false)).toContain('Recent foods');
    expect(showing(true)).not.toContain('Recent foods');
  });

  it('greets an empty page with recents and tabs them once foods are queued', () => {
    expect(foodsPage).toContain(
      'const recentTab = $derived(!replaceId && queued.length > 0);',
    );
    expect(foodsPage).toContain('{#if recentInline}{@render recentList()}{/if}');
    expect(foodsPage).toContain('loadRecentFoods(clockTime())');
    expect(foodsPage).toContain('showResults={!selected && !onRecent}');
  });
});

describe('recent food swipes', () => {
  class Surface extends EventTarget {
    ignored = false;
    closest = vi.fn(() => (this.ignored ? {} : null));
  }
  const pointer = (type: string, clientX = 0) =>
    Object.assign(new Event(type, { cancelable: true }), {
      pointerType: 'touch',
      pointerId: 1,
      isPrimary: true,
      clientX,
      clientY: 0,
    });
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('swipes from rows but leaves ignored controls alone', () => {
    const surface = new Surface();
    const navigate = vi.fn();
    swipe(surface as unknown as HTMLElement, {
      navigate,
      enabled: true,
      ignore: '.queue-button',
    });
    const gesture = () => {
      surface.dispatchEvent(pointer('pointerdown'));
      surface.dispatchEvent(pointer('pointermove', -80));
      surface.dispatchEvent(pointer('pointerup', -80));
    };
    gesture();
    expect(navigate).toHaveBeenCalledExactlyOnceWith(1);
    expect(surface.closest).toHaveBeenCalledWith('.queue-button');
    surface.ignored = true;
    gesture();
    expect(navigate).toHaveBeenCalledTimes(1);
  });
});
