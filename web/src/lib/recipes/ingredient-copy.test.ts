import { expect, it, vi } from 'vitest';
import { createIngredientCopy } from './ingredient-copy.svelte';
import type { FoodDetail } from '../foods/food-detail';

const detail: FoodDetail = {
  name: 'Saved copy', brand: null, barcodes: [], portions: [],
  default_portion_id: '1g', default_quantity: 1,
  nutrients: [{ key: 'energy', amount_per_100g: 123 }],
  portion_reference: null,
};

it('retains a successful creation through a failed detail read, then reads freshly', async () => {
  const read = vi.fn<typeof import('../foods/food-detail').loadFoodDetail>()
    .mockRejectedValueOnce(new Error('read failed'))
    .mockResolvedValueOnce(detail);
  const persist = vi.fn().mockResolvedValue('saved');
  const select = vi.fn();
  const copy = createIngredientCopy(read);
  await expect(copy.run('create', persist, select)).rejects.toThrow('read failed');
  expect(copy.id).toBe('saved');
  expect(select).not.toHaveBeenCalled();
  await copy.run('create', persist, select);
  expect(persist).toHaveBeenCalledTimes(1);
  expect(read.mock.calls).toEqual([['saved'], ['saved']]);
  expect(select).toHaveBeenCalledWith({ id: 'saved', ...detail });
});

it('retains the ID after selection fails and does not reuse settled details', async () => {
  const newer = { ...detail, name: 'Edited after failure' };
  const read = vi.fn().mockResolvedValueOnce(detail).mockResolvedValueOnce(newer);
  const persist = vi.fn().mockResolvedValue('saved');
  const select = vi.fn().mockRejectedValueOnce(new Error('selection failed'))
    .mockResolvedValueOnce(undefined);
  const copy = createIngredientCopy(read);
  await expect(copy.run('create', persist, select)).rejects.toThrow('selection failed');
  await copy.run('create', persist, select);
  expect(persist).toHaveBeenCalledTimes(1);
  expect(select).toHaveBeenLastCalledWith({ id: 'saved', ...newer });
});

it('retries creation after a failed mutation, without reading an invented ID', async () => {
  const read = vi.fn().mockResolvedValue(detail);
  const persist = vi.fn().mockRejectedValueOnce(new Error('save failed'))
    .mockResolvedValueOnce('saved');
  const copy = createIngredientCopy(read);
  await expect(copy.run('create', persist, vi.fn())).rejects.toThrow('save failed');
  expect(copy.id).toBe('');
  expect(read).not.toHaveBeenCalled();
  await copy.run('create', persist, vi.fn());
  expect(persist).toHaveBeenCalledTimes(2);
  expect(copy.id).toBe('saved');
});

it('keeps adjusting existing conversions on every attempt, without creating a copy', async () => {
  const read = vi.fn().mockRejectedValueOnce(new Error('read failed'))
    .mockResolvedValueOnce(detail);
  const update = vi.fn().mockResolvedValue('existing');
  const copy = createIngredientCopy(read);
  await expect(copy.run('adjust', update, vi.fn())).rejects.toThrow('read failed');
  expect(copy.id).toBe('existing');
  await copy.run('adjust', update, vi.fn());
  expect(update).toHaveBeenCalledTimes(2);
  expect(read.mock.calls).toEqual([['existing'], ['existing']]);
});

it('isolates saved identity between forms and preserves default read context omission', async () => {
  const read = vi.fn().mockResolvedValue(detail);
  const first = createIngredientCopy(read);
  const second = createIngredientCopy(read);
  await first.run('create', vi.fn().mockResolvedValue('first'), vi.fn());
  expect(second.id).toBe('');
  await second.run('create', vi.fn().mockResolvedValue('second'), vi.fn());
  expect(read.mock.calls).toEqual([['first'], ['second']]);
});
