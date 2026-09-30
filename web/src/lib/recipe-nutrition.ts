import type { NutrientPer100g } from './nutrition';

/** Match the domain rule: report only nutrients known for every ingredient. */
export function recipeNutrition(
  ingredients: { grams: number; nutrients: NutrientPer100g[] | undefined }[],
  cookedGrams: number
): NutrientPer100g[] {
  if (!ingredients.length || !Number.isFinite(cookedGrams) || cookedGrams <= 0 ||
      ingredients.some((item) => !item.nutrients || !Number.isFinite(item.grams) || item.grams <= 0)) return [];
  return ingredients[0].nutrients!.flatMap(({ key }) => {
    const amounts = ingredients.map((item) => item.nutrients!.find((nutrient) => nutrient.key === key)?.amount_per_100g);
    if (amounts.some((amount) => amount === undefined)) return [];
    const total = amounts.reduce<number>((sum, amount, index) => sum + amount! * ingredients[index].grams / 100, 0);
    return [{ key, amount_per_100g: total * 100 / cookedGrams }];
  });
}
