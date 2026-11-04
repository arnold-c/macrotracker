import { describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';
import {
  createDiaryQueue,
  diaryDraft,
  diaryTime,
  queuedRecipeIngredients,
  type QueuedFood,
} from './diary-queue';
import { writeDescribedIngredients } from '../recipes/recipe-handoff';

const banana: Omit<QueuedFood, 'id'> = {
  food_id: 'banana',
  name: 'Banana',
  brand: null,
  portions: [
    { id: 'medium', name: '1 medium', grams: 118 },
    { id: '1g', name: '1 g', grams: 1 },
  ],
  portion_id: 'medium',
  quantity: 2,
  eaten_at: '2026-09-30T12:00:00Z',
  local_date: '2026-09-30',
  time_zone: 'UTC',
};
function memoryStorage() {
  const values = new Map<string, string>();
  return {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => {
      values.set(key, value);
    },
  };
}

describe('diary queue', () => {
  it('stages distinct entries, persists edits and removals across navigation/refresh', () => {
    const storage = memoryStorage();
    const queue = createDiaryQueue();
    queue.hydrate(storage);
    queue.add([banana, banana]);
    const [first, second] = get(queue).items;
    expect(first.id).not.toBe(second.id);
    queue.update(first.id, '1g', 150);
    queue.remove(second.id);
    const restored = createDiaryQueue();
    restored.hydrate(storage);
    expect(get(restored).items).toEqual([
      { ...first, portion_id: '1g', quantity: 150 },
    ]);
    // Re-mounting a view must not restore stale storage over current drafts.
    restored.hydrate(storage);
    expect(get(restored).items).toHaveLength(1);
  });

  it('removes several selected foods at once', () => {
    const queue = createDiaryQueue();
    queue.add([banana, banana, banana]);
    const [first, second, third] = get(queue).items;
    queue.remove(first.id, third.id);
    expect(get(queue).items).toEqual([second]);
  });

  it('commits only the chosen date and sends only diary fields', async () => {
    const queue = createDiaryQueue();
    queue.add([banana, { ...banana, local_date: '2026-10-01' }]);
    const log = vi.fn().mockResolvedValue(undefined);
    await queue.commit(banana.local_date, log);
    expect(log).toHaveBeenCalledExactlyOnceWith({
      food_id: banana.food_id,
      portion_id: banana.portion_id,
      quantity: 2,
      eaten_at: banana.eaten_at,
      local_date: banana.local_date,
      time_zone: banana.time_zone,
    });
    expect(get(queue).items.map((item) => item.local_date)).toEqual([
      '2026-10-01',
    ]);
    expect(get(queue).busy).toBe(false);
  });

  it('keeps failed and pending items but never retries successful items', async () => {
    const queue = createDiaryQueue();
    const storage = memoryStorage();
    queue.hydrate(storage);
    queue.add([banana, { ...banana, quantity: 3 }, { ...banana, quantity: 4 }]);
    const log = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error('Offline'));
    await expect(queue.commit(banana.local_date, log)).rejects.toThrow(
      'Offline',
    );
    expect(get(queue).items.map((item) => item.quantity)).toEqual([3, 4]);
    expect(get(queue).busy).toBe(false);
    const restored = createDiaryQueue();
    restored.hydrate(storage);
    const retry = vi.fn().mockResolvedValue(undefined);
    await restored.commit(banana.local_date, retry);
    expect(retry.mock.calls.map(([draft]) => draft.quantity)).toEqual([3, 4]);
    expect(get(restored).items).toEqual([]);
  });

  it('validates collapsed edits before writing anything', async () => {
    const queue = createDiaryQueue();
    queue.add([banana, { ...banana, quantity: NaN }]);
    const log = vi.fn();
    await expect(queue.commit(banana.local_date, log)).rejects.toThrow(
      'positive quantity',
    );
    expect(log).not.toHaveBeenCalled();
    expect(get(queue).busy).toBe(false);
    expect(() =>
      diaryDraft({ ...banana, id: 'test', portion_id: 'missing' }),
    ).toThrow('serving');
    for (const quantity of [0, -1, Infinity]) {
      expect(() => diaryDraft({ ...banana, id: 'test', quantity })).toThrow(
        'positive quantity',
      );
    }
  });

  it('blocks edits, additions and duplicate commits while logging', async () => {
    const queue = createDiaryQueue();
    queue.add([banana]);
    const id = get(queue).items[0].id;
    let finish!: () => void;
    const log = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          finish = resolve;
        }),
    );
    const pending = queue.commit(banana.local_date, log);
    expect(get(queue).busy).toBe(true);
    queue.update(id, '1g', 100);
    queue.remove(id);
    expect(() => queue.add([banana])).toThrow('Wait');
    await queue.commit(banana.local_date, log);
    expect(log).toHaveBeenCalledTimes(1);
    expect(get(queue).items[0].quantity).toBe(2);
    finish();
    await pending;
    expect(get(queue).items).toEqual([]);
  });
});

describe('queued recipe', () => {
  it('keeps each serving and quantity as an editable recipe ingredient', () => {
    const items = [
      { ...banana, id: 'a' },
      { ...banana, id: 'b', portion_id: '1g', quantity: 30 },
    ];
    const ingredients = queuedRecipeIngredients(items);
    expect(ingredients).toEqual([
      {
        food_id: 'banana',
        name: 'Banana',
        grams: 236,
        portions: banana.portions,
        portionId: 'medium',
        quantity: 2,
      },
      expect.objectContaining({ grams: 30, portionId: '1g', quantity: 30 }),
    ]);
    const storage = new Map<string, string>();
    expect(() =>
      writeDescribedIngredients(ingredients, {
        getItem: (key) => storage.get(key) ?? null,
        setItem: (key, value) => void storage.set(key, value),
        removeItem: (key) => void storage.delete(key),
      }),
    ).not.toThrow();
  });

  it('rejects a queued food without a valid serving', () => {
    expect(() =>
      queuedRecipeIngredients([{ ...banana, id: 'a', quantity: 0 }]),
    ).toThrow('Banana');
  });
});

describe('local diary time', () => {
  it('records the chosen local day and time rather than a UTC date', () => {
    const draft = diaryTime('2026-09-30', '23:15');
    expect(draft.local_date).toBe('2026-09-30');
    const when = new Date(draft.eaten_at);
    expect(when.getHours()).toBe(23);
    expect(when.getMinutes()).toBe(15);
    expect(draft.time_zone).toBeTruthy();
  });
  it('rejects invalid dates and times', () => {
    for (const [date, time] of [
      ['2026-02-30', '12:00'],
      ['2026-09-30', '24:00'],
      ['2026-09-30', '12:60'],
      ['', '12:00'],
      ['2026-09-30', ''],
    ]) {
      expect(() => diaryTime(date, time)).toThrow('valid');
    }
  });
});
