import type { Food } from '../foods/food-search';

export interface DescribedSource {
  source_text: string;
  source_grams: number | null;
}

/** Source amounts are a read-only reference, never the edited selected mass. */
export function describedIngredient(
  source: DescribedSource,
  food: Pick<Food, 'id' | 'name' | 'brand'>,
  grams: number,
) {
  return {
    food_id: food.id,
    name: food.name,
    brand: food.brand,
    grams,
    source: { text: source.source_text, grams: source.source_grams },
  };
}
