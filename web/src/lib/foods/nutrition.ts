export const mainMacroDisplay = [
  { key: 'energy', label: 'Calories', unit: 'kcal' },
  { key: 'protein', label: 'Protein', unit: 'g' },
  { key: 'carbohydrate', label: 'Carbs', unit: 'g' },
  { key: 'fat', label: 'Fat', unit: 'g' },
];
export const recipeMacroDisplay = [
  ...mainMacroDisplay,
  { key: 'fibre', label: 'Fibre', unit: 'g' },
  { key: 'sugars', label: 'Sugars', unit: 'g' },
];

export interface NutrientPer100g {
  key: string;
  amount_per_100g: number;
}

/** Undefined means the catalogue did not report this nutrient, not zero. */
export function forPortion(
  nutrients: NutrientPer100g[],
  key: string,
  grams: number,
): number | undefined {
  const per100g = nutrients.find(
    (nutrient) => nutrient.key === key,
  )?.amount_per_100g;
  return per100g === undefined ? undefined : (per100g * grams) / 100;
}
