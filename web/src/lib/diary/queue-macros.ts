import { forPortion, type NutrientPer100g } from '../foods/nutrition';
import { diaryNutrients } from './diary-totals';
import type { QueuedFood } from './diary-queue';

/** Main macros for the queued foods at their chosen amounts, keyed as the
 * diary keys them. A macro is unknown (undefined) until every food's
 * nutrition has loaded; a nutrient a food does not report counts as 0, as
 * it would once logged. */
export function queueMacros(
  items: QueuedFood[],
  per100g: Record<string, NutrientPer100g[] | undefined>,
): Record<string, number | undefined> {
  const loaded = items.every((item) => per100g[item.food_id]);
  return Object.fromEntries(
    diaryNutrients.map((key) => [
      key,
      loaded
        ? items.reduce((total, item) => {
            const grams =
              (item.portions.find((p) => p.id === item.portion_id)?.grams ??
                0) * item.quantity;
            return (
              total + (forPortion(per100g[item.food_id]!, key, grams) ?? 0)
            );
          }, 0)
        : undefined,
    ]),
  );
}
