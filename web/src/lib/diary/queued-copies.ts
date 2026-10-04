import type { DiaryEntry } from '../api';
import { destinationTimes } from './diary-destination';
import { diaryDraft, type QueuedFood } from './diary-queue';
import {
  isVolumeOnly,
  millilitrePortion,
  portionChoices,
  type Portion,
} from '../foods/portions';

/** Prepare every copy before staging any, leaving source entries untouched. */
export async function queuedCopies(
  entries: DiaryEntry[],
  destination: string,
  loadPortions: (foodId: string) => Promise<Portion[]>,
): Promise<Omit<QueuedFood, 'id'>[]> {
  const [date, time] = destination.split('T');
  const times = destinationTimes(entries, date ?? '', time ?? '');
  const portionsByFood = new Map(
    await Promise.all(
      [...new Set(entries.map((entry) => entry.food_id))].map(
        async (foodId) => [foodId, await loadPortions(foodId)] as const,
      ),
    ),
  );
  return entries.map((entry, index) => {
    const portions = portionsByFood.get(entry.food_id)!;
    const available = portionChoices(portions).some(
      (portion) => portion.id === entry.portion_id,
    );
    // Legacy/retired measures become direct amounts, preserving the original mass.
    const ml =
      !available && isVolumeOnly(entry.portion_name)
        ? millilitrePortion(portions)
        : undefined;
    const item = {
      food_id: entry.food_id,
      name: entry.food_name,
      brand: entry.brand,
      portions,
      portion_id: available ? entry.portion_id : (ml?.id ?? '1g'),
      quantity: available
        ? entry.quantity
        : ml
          ? entry.grams / ml.grams
          : entry.grams,
      ...times[index],
    };
    diaryDraft({ ...item, id: 'draft' });
    return item;
  });
}
