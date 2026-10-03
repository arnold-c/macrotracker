import { describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';
import type { DiaryEntry } from '../api';
import { createDiaryQueue, diaryDraft } from './diary-queue';
import { queuedCopies } from './queued-copies';

const portions = [
  { id: 'slice', name: '1 slice', grams: 30 },
  { id: '100g', name: '100 g', grams: 100 },
  { id: '1g', name: '1 g', grams: 1 },
  { id: '1oz', name: '1 oz', grams: 28.349523125 },
];
const entry: DiaryEntry = {
  id: 'source-entry',
  food_id: 'bread',
  food_name: 'Bread',
  brand: 'Bakery',
  portion_id: 'slice',
  portion_name: '1 slice',
  quantity: 2,
  grams: 60,
  eaten_at: '2026-09-28T08:30:00Z',
  local_date: '2026-09-28',
  time_zone: 'UTC',
  nutrients: [{ key: 'energy', amount: 150 }],
};
const destination = '2026-09-30T18:45';

describe('queued diary copies', () => {
  it('preserves food, serving and quantity, uses destination time, and never mutates the source', async () => {
    const original = structuredClone(entry);
    const load = vi.fn().mockResolvedValue(portions);
    const [draft] = await queuedCopies([entry], destination, load);
    expect(load).toHaveBeenCalledExactlyOnceWith('bread');
    expect(draft).toMatchObject({
      food_id: 'bread',
      name: 'Bread',
      brand: 'Bakery',
      portion_id: 'slice',
      quantity: 2,
      local_date: '2026-09-30',
      portions,
    });
    expect(new Date(draft.eaten_at).getHours()).toBe(18);
    expect(new Date(draft.eaten_at).getMinutes()).toBe(45);
    expect(draft).not.toHaveProperty('nutrients');
    expect(draft).not.toHaveProperty('id');
    expect(entry).toEqual(original);
  });

  it('loads each food once while retaining multiple selected entries in order', async () => {
    const load = vi.fn().mockResolvedValue(portions);
    const drafts = await queuedCopies(
      [
        entry,
        {
          ...entry,
          id: 'second',
          quantity: 3,
          eaten_at: '2026-09-28T19:15:00Z',
        },
      ],
      destination,
      load,
    );
    expect(load).toHaveBeenCalledTimes(1);
    expect(drafts.map((draft) => draft.quantity)).toEqual([2, 3]);
    expect(drafts[0].eaten_at).toBe(drafts[1].eaten_at);
  });

  it('keeps individual source wall-clock times when the destination time is blank', async () => {
    const drafts = await queuedCopies(
      [
        entry,
        {
          ...entry,
          id: 'second',
          eaten_at: '2026-09-28T19:15:42Z',
          time_zone: 'America/New_York',
        },
      ],
      '2026-09-30T',
      async () => portions,
    );
    expect(
      drafts.map((draft) => {
        const when = new Date(draft.eaten_at);
        return [when.getHours(), when.getMinutes(), when.getSeconds()];
      }),
    ).toEqual([
      [8, 30, 0],
      [15, 15, 42],
    ]);
    expect(drafts.map((draft) => draft.local_date)).toEqual([
      '2026-09-30',
      '2026-09-30',
    ]);
  });

  it('converts legacy masses and retired portions to editable grams', async () => {
    for (const portion_id of ['100g', 'retired']) {
      const [draft] = await queuedCopies(
        [
          {
            ...entry,
            portion_id,
            portion_name: '100 g',
            quantity: 1.5,
            grams: 150,
          },
        ],
        destination,
        async () => portions,
      );
      expect(draft).toMatchObject({ portion_id: '1g', quantity: 150 });
    }
  });

  it('preserves legacy liquid amounts when a direct mL measure is available', async () => {
    const [draft] = await queuedCopies(
      [{ ...entry, portion_id: 'old', portion_name: '100 mL', grams: 210 }],
      destination,
      async () => [...portions, { id: 'ml', name: '1 mL', grams: 1.05 }],
    );
    expect(draft).toMatchObject({ portion_id: 'ml', quantity: 200 });
  });

  it('fails before staging on invalid destinations or unavailable foods', async () => {
    const load = vi.fn().mockResolvedValue(portions);
    await expect(
      queuedCopies([entry], '2026-02-30T12:00', load),
    ).rejects.toThrow('valid');
    expect(load).not.toHaveBeenCalled();
    await expect(
      queuedCopies(
        [entry, { ...entry, food_id: 'deleted' }],
        destination,
        async (id) => {
          if (id === 'deleted') throw new Error('Food unavailable');
          return portions;
        },
      ),
    ).rejects.toThrow('Food unavailable');
  });

  it('merges copies and new foods into the target queue, allowing edits before one commit', async () => {
    const queue = createDiaryQueue();
    const [manual] = await queuedCopies(
      [entry],
      destination,
      async () => portions,
    );
    queue.add([
      {
        ...manual,
        name: 'Already staged',
        quantity: 1,
        local_date: '2026-09-29',
      },
      { ...manual, name: 'Manual target food', quantity: 1 },
    ]);
    queue.add(await queuedCopies([entry], destination, async () => portions));
    queue.add([{ ...manual, name: 'Another manual food', quantity: 4 }]);
    const copy = get(queue).items.find((item) => item.name === 'Bread')!;
    queue.update(copy.id, '1g', 90);
    expect(
      diaryDraft(get(queue).items.find((item) => item.id === copy.id)!),
    ).toMatchObject({ portion_id: '1g', quantity: 90 });
    const log = vi.fn().mockResolvedValue(undefined);
    await queue.commit('2026-09-30', log);
    expect(log.mock.calls.map(([draft]) => draft.quantity)).toEqual([1, 90, 4]);
    expect(get(queue).items.map((item) => item.local_date)).toEqual([
      '2026-09-29',
    ]);
  });
});
