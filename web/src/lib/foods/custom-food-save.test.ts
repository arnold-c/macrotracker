import { expect, it } from 'vitest';
import {
  clockTime,
  queuedNewFood,
  saveAction,
  savedOnlyDestination,
} from './custom-food-save';
import type { FoodDetail } from './food-detail';
import editor from '../../routes/custom-food/+page.svelte?raw';

const button = (value: string | null) =>
  ({ getAttribute: () => value }) as unknown as HTMLElement;

it('logs by default, or saves only / queues from their buttons', () => {
  expect(saveAction(null)).toBe('log');
  expect(saveAction(button('log'))).toBe('log');
  expect(saveAction(button('queue'))).toBe('queue');
  expect(saveAction(button('save'))).toBe('save');
  expect(editor).toContain('value="queue"');
  expect(editor).toContain('value="save"');
  expect(editor).toContain('Save without logging');
});

it('queues a new food at its default serving and the chosen time', () => {
  const food: FoodDetail = {
    name: 'Granola',
    brand: 'Oats Co',
    barcodes: [],
    portions: [
      { id: 'serving', name: '1 cup', grams: 55 },
      { id: '1g', name: '1 g', grams: 1 },
    ],
    default_portion_id: 'serving',
    default_quantity: 1,
    nutrients: [],
    portion_reference: null,
  };
  const queued = queuedNewFood('new-id', food, '2026-10-30', '08:15');
  expect(queued).toMatchObject({
    food_id: 'new-id',
    portion_id: 'serving',
    quantity: 1,
    local_date: '2026-10-30',
    name: 'Granola',
    brand: 'Oats Co',
    portions: food.portions,
  });
  expect(new Date(queued.eaten_at).getHours()).toBe(8);
  expect(() => queuedNewFood('new-id', food, '2026-10-30', '')).toThrow();
});

it('returns to the diary day or the Library after saving only', () => {
  expect(savedOnlyDestination('2026-10-30')).toBe('/diary?date=2026-10-30');
  expect(savedOnlyDestination(null)).toBe('/library/custom');
  expect(clockTime(new Date(2026, 9, 30, 7, 5))).toBe('07:05');
});

it('validates the queue before creating the food, then returns to search', () => {
  const save = editor.slice(editor.indexOf('async function save('));
  expect(save.indexOf('diaryTime(date, logTime)')).toBeLessThan(
    save.indexOf("api<{ id: string }>('/custom-foods'"),
  );
  expect(save).toContain(
    'withDiaryTime(`/foods?date=${encodeURIComponent(date)}`, logTime)',
  );
});
