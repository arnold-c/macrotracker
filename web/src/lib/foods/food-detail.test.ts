import { afterEach, expect, it, vi } from 'vitest';
import { ApiError } from '../api';
import { loadFoodDetail } from './food-detail';

afterEach(() => vi.unstubAllGlobals());

it('keeps omitted meal context distinct from an explicit meal clock', async () => {
  const fetch = vi.fn((_path: RequestInfo | URL, _init?: RequestInit) =>
    Promise.resolve(new Response('{}')),
  );
  vi.stubGlobal('fetch', fetch);
  await loadFoodDetail('food/id');
  await loadFoodDetail('food/id', { time: '08:30' });
  expect(fetch.mock.calls.map((call) => call[0])).toEqual([
    '/api/v1/foods/food%2Fid',
    '/api/v1/foods/food%2Fid?time=08%3A30',
  ]);
});

it('returns one complete response without retaining a mutable or owner-wide cache', async () => {
  let count = 0;
  const fetch = vi.fn(() => Promise.resolve(Response.json({
    name: 'Food', brand: null, barcodes: [], portions: [],
    default_portion_id: '1g', default_quantity: 100,
    nutrients: [{ key: 'energy', amount_per_100g: ++count }],
    portion_reference: null,
  })));
  vi.stubGlobal('fetch', fetch);
  expect((await loadFoodDetail('id')).nutrients[0].amount_per_100g).toBe(1);
  expect((await loadFoodDetail('id')).nutrients[0].amount_per_100g).toBe(2);
  expect(fetch).toHaveBeenCalledTimes(2);
});

it('keeps detail failures as errors, never empty nutrient profiles', async () => {
  vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(new Response('missing', {
    status: 404, headers: { 'content-type': 'text/plain' },
  }))));
  await expect(loadFoodDetail('missing')).rejects.toBeInstanceOf(ApiError);
});
