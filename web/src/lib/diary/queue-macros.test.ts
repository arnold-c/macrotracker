import { describe, expect, it } from 'vitest';
import { queueMacros } from './queue-macros';
import type { QueuedFood } from './diary-queue';

const item = (
  food_id: string,
  portion_id: string,
  quantity: number,
): QueuedFood => ({
  id: `${food_id}-${portion_id}`,
  food_id,
  name: food_id,
  brand: null,
  portions: [
    { id: 'medium', name: '1 medium', grams: 118 },
    { id: '1g', name: '1 g', grams: 1 },
  ],
  portion_id,
  quantity,
  eaten_at: '2026-11-03T12:00:00Z',
  local_date: '2026-11-03',
  time_zone: 'UTC',
});
const banana = [
  { key: 'energy', amount_per_100g: 89 },
  { key: 'protein', amount_per_100g: 1.1 },
  { key: 'carbohydrate', amount_per_100g: 22.8 },
  { key: 'fat', amount_per_100g: 0.3 },
];
const oil = [
  { key: 'energy', amount_per_100g: 884 },
  { key: 'fat', amount_per_100g: 100 },
];

describe('queue macros', () => {
  it('totals the main macros at each queued amount', () => {
    const totals = queueMacros(
      [item('banana', 'medium', 2), item('oil', '1g', 10)],
      { banana, oil },
    );
    expect(totals.energy).toBeCloseTo(89 * 2.36 + 88.4);
    expect(totals.protein).toBeCloseTo(1.1 * 2.36); // oil reports none
    expect(totals.carbohydrate).toBeCloseTo(22.8 * 2.36);
    expect(totals.fat).toBeCloseTo(0.3 * 2.36 + 10);
  });

  it('is unknown until every food has loaded', () => {
    const totals = queueMacros(
      [item('banana', 'medium', 1), item('oil', '1g', 10)],
      { banana },
    );
    expect(Object.values(totals)).toEqual([
      undefined,
      undefined,
      undefined,
      undefined,
    ]);
  });

  it('is zero for an empty queue', () => {
    expect(queueMacros([], {}).energy).toBe(0);
  });
});
