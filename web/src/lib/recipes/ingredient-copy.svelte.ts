import { loadFoodDetail, type FoodDetail } from '../foods/food-detail';

type CopyFlow = 'create' | 'adjust';
type CopiedFood = FoodDetail & { id: string };

/** One mounted copy form owns its saved identity, not a cache of food details.
 * The form serializes attempts with its busy state. Adjustments always write;
 * fresh copies write once, retaining identity through read/selection failures.
 * Create per form and discard on view/owner changes; never share it globally. */
export function createIngredientCopy(
  read: typeof loadFoodDetail = loadFoodDetail,
) {
  let id = $state('');
  return {
    get id() {
      return id;
    },
    async run(
      flow: CopyFlow,
      persist: () => Promise<string>,
      select: (food: CopiedFood) => void | Promise<void>,
    ): Promise<void> {
      if (!id || flow === 'adjust') id = await persist();
      const detail = await read(id);
      await select({ id, ...detail });
    },
  };
}
