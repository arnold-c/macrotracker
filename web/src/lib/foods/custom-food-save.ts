import { diaryTime, type QueuedFood } from '../diary/diary-queue';
import type { FoodDetail } from './food-detail';
import { initialPortion } from './portions';

/** What saving a newly created food does next. */
export type SaveAction = 'log' | 'queue' | 'save';

export function saveAction(submitter: HTMLElement | null): SaveAction {
  const value = submitter?.getAttribute('value');
  return value === 'queue' || value === 'save' ? value : 'log';
}

/** A new food queued at its default serving for the chosen diary time. */
export function queuedNewFood(
  id: string,
  food: FoodDetail,
  date: string,
  time: string,
): Omit<QueuedFood, 'id'> {
  const portion = initialPortion(
    food.portions,
    food.default_portion_id,
    food.default_quantity,
  );
  return {
    food_id: id,
    portion_id: portion.id,
    quantity: portion.quantity,
    ...diaryTime(date, time),
    name: food.name,
    brand: food.brand,
    portions: food.portions,
  };
}

/** Saving without logging returns to the diary day the editor was opened
 * for, or to the Library when it was opened without one. */
export function savedOnlyDestination(diaryDate: string | null): string {
  return diaryDate
    ? `/diary?date=${encodeURIComponent(diaryDate)}`
    : '/library/custom';
}

/** HH:MM on the phone's clock. */
export function clockTime(now = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${pad(now.getHours())}:${pad(now.getMinutes())}`;
}
