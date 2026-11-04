import { writable } from 'svelte/store';
import { api, json, localDay, deviceTimeZone } from '../api';
import type { Portion } from '../foods/portions';

export interface DiaryDraft {
  food_id: string;
  portion_id: string;
  quantity: number;
  eaten_at: string;
  local_date: string;
  time_zone: string;
}
export interface QueuedFood extends DiaryDraft {
  id: string;
  name: string;
  brand: string | null;
  portions: Portion[];
}
const storageKey = 'diary-food-queue-v1';
type QueueState = { items: QueuedFood[]; busy: boolean };
type QueueStorage = Pick<Storage, 'getItem' | 'setItem'>;

export function diaryTime(
  date: string,
  time: string,
): Pick<DiaryDraft, 'eaten_at' | 'local_date' | 'time_zone'> {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date) || !/^\d{2}:\d{2}$/.test(time)) {
    throw new Error('Choose a valid date and time.');
  }
  const [year, month, day] = date.split('-').map(Number);
  const [hour, minute] = time.split(':').map(Number);
  const eaten = new Date(year, month - 1, day, hour, minute);
  if (
    localDay(eaten) !== date ||
    eaten.getHours() !== hour ||
    eaten.getMinutes() !== minute
  ) {
    throw new Error('Choose a valid local time for this day.');
  }
  return {
    eaten_at: eaten.toISOString(),
    local_date: date,
    time_zone: deviceTimeZone(),
  };
}

export function diaryDraft(item: QueuedFood): DiaryDraft {
  const portion = item.portions.find((p) => p.id === item.portion_id);
  if (!portion || !Number.isFinite(item.quantity) || item.quantity <= 0) {
    throw new Error(
      `Choose a serving and a positive quantity for ${item.name}.`,
    );
  }
  return {
    food_id: item.food_id,
    portion_id: item.portion_id,
    quantity: item.quantity,
    eaten_at: item.eaten_at,
    local_date: item.local_date,
    time_zone: item.time_zone,
  };
}

/** A queue draft for `food` at a chosen serving, date and local time. */
export function queuedFood(
  food: { id: string; name: string; brand: string | null },
  portions: Portion[],
  amount: { id: string; quantity: number },
  date: string,
  time: string,
): Omit<QueuedFood, 'id'> {
  return {
    food_id: food.id,
    portion_id: amount.id,
    quantity: amount.quantity,
    ...diaryTime(date, time),
    name: food.name,
    brand: food.brand,
    portions,
  };
}

/** Recipe ingredients keep each queued food's serving and quantity for review. */
export function queuedRecipeIngredients(items: QueuedFood[]) {
  return items.map((item) => {
    const { portion_id, quantity } = diaryDraft(item);
    const portion = item.portions.find((p) => p.id === portion_id)!;
    return {
      food_id: item.food_id,
      name: item.name,
      grams: portion.grams * quantity,
      portions: item.portions,
      portionId: portion_id,
      quantity,
    };
  });
}

/** Tab-local drafts, shared by manual logging and the diary. No diary writes until commit. */
export function createDiaryQueue() {
  let state: QueueState = { items: [], busy: false };
  const store = writable(state);
  let storage: QueueStorage | undefined;
  function publish(items: QueuedFood[]) {
    // Save before publishing so a storage failure cannot silently lose a draft.
    storage?.setItem(storageKey, JSON.stringify(items));
    state = { ...state, items };
    store.set(state);
  }
  function setBusy(busy: boolean) {
    state = { ...state, busy };
    store.set(state);
  }
  return {
    subscribe: store.subscribe,
    hydrate(target: QueueStorage) {
      if (storage) return;
      const saved = target.getItem(storageKey);
      if (saved) {
        const items: QueuedFood[] = JSON.parse(saved);
        if (
          !Array.isArray(items) ||
          items.some(
            (item) =>
              !item ||
              typeof item.id !== 'string' ||
              typeof item.name !== 'string' ||
              typeof item.local_date !== 'string' ||
              !Array.isArray(item.portions),
          )
        ) {
          throw new Error('Could not restore the food queue.');
        }
        state = { ...state, items };
        store.set(state);
      }
      storage = target;
    },
    add(items: Omit<QueuedFood, 'id'>[]) {
      if (state.busy)
        throw new Error('Wait for queued foods to finish logging.');
      publish([
        ...state.items,
        ...items.map((item) => ({ ...item, id: crypto.randomUUID() })),
      ]);
    },
    update(id: string, portion_id: string, quantity: number) {
      if (!state.busy)
        publish(
          state.items.map((item) =>
            item.id === id ? { ...item, portion_id, quantity } : item,
          ),
        );
    },
    /** Remove one or more queued foods in a single save. */
    remove(...ids: string[]) {
      if (!state.busy)
        publish(state.items.filter((item) => !ids.includes(item.id)));
    },
    async commit(date: string, log: (draft: DiaryDraft) => Promise<unknown>) {
      if (state.busy) return;
      const items = state.items.filter((item) => item.local_date === date);
      // Validate the whole date before logging any items, including collapsed editors.
      const drafts = items.map(diaryDraft);
      setBusy(true);
      try {
        for (const [index, item] of items.entries()) {
          await log(drafts[index]);
          // Remove each success so a retry after an API failure does not duplicate it.
          publish(state.items.filter((queued) => queued.id !== item.id));
        }
      } finally {
        setBusy(false);
      }
    },
  };
}

export const diaryQueue = createDiaryQueue();

/** Post every queued food for `date` to the diary, one entry at a time. */
export function logQueuedFoods(date: string): Promise<void> {
  return diaryQueue.commit(date, (draft) =>
    api('/diary', { method: 'POST', ...json(draft) }),
  );
}
