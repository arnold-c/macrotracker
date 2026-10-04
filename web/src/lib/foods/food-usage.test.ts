import { afterEach, expect, it, vi } from 'vitest';
import { foodUsage, usageLabel } from './food-usage';
afterEach(() => vi.unstubAllGlobals());
it('batches and deduplicates visible foods without caching stale results', async () => {
  const usage = {
    eaten_at: '2026-01-01T04:30:00Z',
    local_date: '2025-12-31',
    time_zone: 'America/Toronto',
    portion_id: '1g',
    portion_name: '1 g',
    quantity: 175,
    grams: 175,
  };
  const fetch = vi.fn().mockResolvedValue({
    ok: true,
    status: 200,
    json: async () => ({ apple: usage, banana: null }),
  });
  vi.stubGlobal('fetch', fetch);
  expect(
    await Promise.all([
      foodUsage('apple'),
      foodUsage('banana'),
      foodUsage('apple'),
    ]),
  ).toEqual([usage, null, usage]);
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(fetch.mock.calls[0][0]).toBe('/api/v1/foods/usage?ids=apple%2Cbanana');
  await foodUsage('apple');
  expect(fetch).toHaveBeenCalledTimes(2);
  expect(usageLabel(usage)).toContain('2025-12-31');
  expect(usageLabel(usage)).toContain('(175 g)');
  expect(
    usageLabel({
      ...usage,
      portion_id: 'slice',
      portion_name: '1 slice',
      quantity: 2,
    }),
  ).toContain('(2 × 1 slice)');
  expect(usageLabel({ ...usage, portion_id: '1oz', quantity: 2.5 })).toContain(
    '(2.5 oz)',
  );
  expect(
    usageLabel({
      ...usage,
      portion_id: 'ml',
      portion_name: '1 mL',
      quantity: 250,
    }),
  ).toContain('(250 mL)');
  expect(usageLabel(null)).toBe('Never logged');
});
it('rejects failed requests rather than labelling foods never logged', async () => {
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 500 }));
  await expect(foodUsage('apple')).rejects.toThrow('500');
});
