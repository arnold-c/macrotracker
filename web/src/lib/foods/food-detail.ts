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

export function validQuantity(quantity: number): boolean {
  return Number.isFinite(quantity) && quantity > 0;
}

type MassPolicy =
  | { flow: 'manual' | 'described' | 'one-time' }
  | { flow: 'saved'; grams: number };

/** Preserve each flow's missing-portion and invalid-input policy explicitly.
 * Validation is separate from preview arithmetic; never reset reviewed amounts. */
export function selectedFoodMass(
  portions: Portion[],
  portionId: string,
  quantity: number,
  policy: MassPolicy,
): number {
  const portion = portions.find((item) => item.id === portionId);
  switch (policy.flow) {
    case 'manual':
      return (portion?.grams || 0) * quantity;
    case 'described':
      return portion && validQuantity(quantity) ? portion.grams * quantity : 0;
    case 'saved':
      return portion ? portion.grams * quantity : policy.grams;
    case 'one-time':
      return quantity * (portion?.grams ?? 1);
  }
}

/** Independent row selections within one component; never a data cache.
 * A weak key owns its latest request, even when the food ID has not changed. */
export function createFoodDetailRequests<Key extends object>(
  read: typeof loadFoodDetail = loadFoodDetail,
) {
  let generation = 0;
  const latest = new WeakMap<Key, object>();
  return {
    invalidate(key?: Key) {
      if (key) latest.delete(key);
      else generation += 1;
    },
    async load(
      key: Key,
      id: string,
      meal?: { time?: string },
    ): Promise<FoodDetail | undefined> {
      const scope = generation;
      const request = {};
      latest.set(key, request);
      const current = () =>
        scope === generation && latest.get(key) === request;
      try {
        const detail = await read(id, meal);
        return current() ? detail : undefined;
      } catch (error) {
        if (current()) throw error;
        return undefined;
      }
    },
  };
}

/** Single-selection facade over the same row lifecycle. */
export function createFoodDetailRequest(
  read: typeof loadFoodDetail = loadFoodDetail,
) {
  const requests = createFoodDetailRequests(read);
  const key = {};
  return {
    invalidate: () => requests.invalidate(),
    load: (id: string, meal?: { time?: string }) =>
      requests.load(key, id, meal),
  };
}
