import { api } from '../api';
import { foodTimeQuery } from './food-time';
import type { NutrientPer100g } from './nutrition';
import type { Portion } from './portions';
import type { PortionReference } from './serving-lookup';

/** One detail response owns portions, defaults, nutrients and provenance. */
export interface FoodDetail {
  name: string;
  brand: string | null;
  barcodes: string[];
  portions: Portion[];
  default_portion_id: string;
  default_quantity: number;
  nutrients: NutrientPer100g[];
  portion_reference: PortionReference | null;
}

/** Omission keeps latest-usage policy; an explicit meal uses its local clock.
 * No global cache: mutable food definitions and owner changes require fresh reads. */
export function loadFoodDetail(
  id: string,
  meal?: { time?: string },
): Promise<FoodDetail> {
  const query = meal ? `?${foodTimeQuery(meal.time)}` : '';
  return api<FoodDetail>(`/foods/${encodeURIComponent(id)}${query}`);
}

/** Request-local selection ownership, including repeated selection of the same ID.
 * Stale success/failure is ignored; invalidation never caches or publishes data. */
export function createFoodDetailRequest(
  read: typeof loadFoodDetail = loadFoodDetail,
) {
  let generation = 0;
  return {
    invalidate() {
      generation += 1;
    },
    async load(
      id: string,
      meal?: { time?: string },
    ): Promise<FoodDetail | undefined> {
      const current = ++generation;
      try {
        const detail = await read(id, meal);
        return current === generation ? detail : undefined;
      } catch (error) {
        if (current === generation) throw error;
        return undefined;
      }
    },
  };
}
