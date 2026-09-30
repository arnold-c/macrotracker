import type { NutrientPer100g } from './nutrition';

/** Explain why displayed recipe nutrients cannot be calculated, ingredient by ingredient. */
export function ingredientNutritionIssues(
  ingredients: { name: string; foodId: string; nutrients: NutrientPer100g[] | undefined; failed?: boolean }[],
  nutrients: { key: string; label: string }[]
): { name: string; message: string }[] {
  return ingredients.flatMap((item) => {
    const name = item.name || 'Unmatched ingredient';
    if (!item.foodId) return [{ name, message: 'No catalogue match. Choose a food to calculate nutrition.' }];
    if (item.failed) return [{ name, message: 'Could not load nutrition. Retry loading or choose a different food.' }];
    if (!item.nutrients) return [{ name, message: 'Nutrition is still loading.' }];
    if (!item.nutrients.length) return [{ name, message: 'No nutrition information. Replace this ingredient with a food that reports nutrition.' }];
    const missing = nutrients.filter(({ key }) => !item.nutrients!.some((nutrient) => nutrient.key === key));
    return missing.length ? [{ name, message: `Missing ${missing.map(({ label }) => label.toLowerCase()).join(', ')}. These recipe totals cannot be calculated until every ingredient reports them.` }] : [];
  });
}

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
