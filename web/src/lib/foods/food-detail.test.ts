import { afterEach, expect, it, vi } from 'vitest';
import { ApiError } from '../api';
import {
  loadFoodDetail,
  createFoodDetailRequests,
  createFoodDetailReader,
  selectedFoodMass,
  validQuantity,
  type FoodDetail,
} from './food-detail';

afterEach(() => vi.unstubAllGlobals());

it('deduplicates only pending editor reads with the same resolved meal clock', async () => {
  const pending: ((value: FoodDetail) => void)[] = [];
  const read = vi.fn(() => new Promise<FoodDetail>((resolve) => {
    pending.push(resolve);
  }));
  const reader = createFoodDetailReader(read);
  const morning = reader('id', { time: '08:00' });
  expect(reader('id', { time: '08:00' })).toBe(morning);
  const noon = reader('id', { time: '12:00' });
  const omitted = reader('id');
  expect(read).toHaveBeenCalledTimes(3);
  const detail: FoodDetail = {
    name: 'Food', brand: null, barcodes: [], portions: [],
    default_portion_id: '1g', default_quantity: 100,
    nutrients: [], portion_reference: null,
  };
  pending.forEach((resolve) => resolve(detail));
  await Promise.all([morning, noon, omitted]);
  const refreshed = reader('id', { time: '08:00' });
  expect(read).toHaveBeenCalledTimes(4);
  pending[3](detail);
  await refreshed;
});

it('evicts failed reads for retry and keeps owners in independent readers', async () => {
  const read = vi.fn(async () => { throw new Error('unavailable'); });
  const alice = createFoodDetailReader(read);
  const bob = createFoodDetailReader(read);
  await expect(alice('id')).rejects.toThrow('unavailable');
  await expect(alice('id')).rejects.toThrow('unavailable');
  await expect(bob('id')).rejects.toThrow('unavailable');
  expect(read).toHaveBeenCalledTimes(3);
});

it('preserves explicit preview mass policies instead of resetting reviewed amounts', () => {
  const portions = [{ id: 'cup', name: '1 cup', grams: 80 }];
  for (const flow of ['manual', 'described', 'one-time'] as const)
    expect(selectedFoodMass(portions, 'cup', 1.5, { flow })).toBe(120);
  expect(selectedFoodMass(portions, 'cup', 1.5, { flow: 'saved', grams: 70 })).toBe(120);
  expect(selectedFoodMass([], 'retired', 1.5, { flow: 'saved', grams: 70 })).toBe(70);
  expect(selectedFoodMass([], 'retired', 1.5, { flow: 'one-time' })).toBe(1.5);
  expect(selectedFoodMass([], 'retired', 1.5, { flow: 'manual' })).toBe(0);
  expect(selectedFoodMass(portions, 'cup', -1, { flow: 'described' })).toBe(0);
  expect(selectedFoodMass(portions, 'cup', -1, { flow: 'manual' })).toBe(-80);
  expect(selectedFoodMass([], 'retired', NaN, { flow: 'manual' })).toBeNaN();
  expect(selectedFoodMass([], 'retired', NaN, { flow: 'described' })).toBe(0);
});

it('validates quantity independently of preview arithmetic', () => {
  expect(validQuantity(0.5)).toBe(true);
  for (const quantity of [0, -1, NaN, Infinity, -Infinity])
    expect(validQuantity(quantity)).toBe(false);
});

it('keeps ingredient rows independent and invalidates only the chosen row', async () => {
  const pending: ((detail: FoodDetail) => void)[] = [];
  const read = vi.fn(() => new Promise<FoodDetail>((resolve) => {
    pending.push(resolve);
  }));
  const requests = createFoodDetailRequests(read);
  const firstRow = {};
  const secondRow = {};
  const first = requests.load(firstRow, 'same', { time: '08:00' });
  const second = requests.load(secondRow, 'same', { time: '12:00' });
  requests.invalidate(firstRow);
  const detail: FoodDetail = {
    name: 'Food', brand: null, barcodes: [], portions: [],
    default_portion_id: '1g', default_quantity: 100,
    nutrients: [], portion_reference: null,
  };
  pending[0](detail);
  pending[1](detail);
  expect(await first).toBeUndefined();
  expect(await second).toBe(detail);
  expect(read.mock.calls).toEqual([
    ['same', { time: '08:00' }],
    ['same', { time: '12:00' }],
  ]);
  const abandoned = requests.load(secondRow, 'same');
  requests.invalidate();
  pending[2](detail);
  expect(await abandoned).toBeUndefined();
});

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

it('ignores late same-ID selection responses and invalidated failures', async () => {
  const { createFoodDetailRequest } = await import('./food-detail');
  const pending: {
    resolve: (value: FoodDetail) => void;
    reject: (error: unknown) => void;
  }[] = [];
  const read = vi.fn(
    () => new Promise<FoodDetail>((resolve, reject) => {
      pending.push({ resolve, reject });
    }),
  );
  const request = createFoodDetailRequest(read);
  const first = request.load('same');
  const second = request.load('same');
  const latest: FoodDetail = {
    name: 'reviewed',
    brand: null,
    barcodes: [],
    portions: [],
    default_portion_id: '1g',
    default_quantity: 100,
    nutrients: [],
    portion_reference: null,
  };
  pending[1].resolve(latest);
  expect(await second).toBe(latest);
  pending[0].resolve({ ...latest, name: 'outdated' });
  expect(await first).toBeUndefined();
  const abandoned = request.load('abandoned');
  request.invalidate();
  pending[2].reject(new Error('old failure'));
  expect(await abandoned).toBeUndefined();
  const failed = request.load('current');
  pending[3].reject(new Error('current failure'));
  await expect(failed).rejects.toThrow('current failure');
});
