import type { FoodDetail } from './food-detail';
import type { PortionReference } from './serving-lookup';
import { requiredRecipeNutrients } from '../recipes/recipe-nutrition';

/** Pure Library projection; synthetic inputs need not include transport metadata. */
export interface LibraryFoodDetail extends Pick<FoodDetail, 'nutrients' | 'portions'> {
  portion_reference?: PortionReference | null;
}
export interface LibraryRecipeDetail {
  cooked_grams: number;
  servings: number;
  nutrition_basis: string;
  export_notes: string;
  reference_url: string | null;
  import_source:
    { kind: 'url'; url: string } | { kind: 'photo'; image: string } | null;
  ingredients: {
    food_id: string;
    name: string;
    grams: number;
    nutrients: Record<string, number>;
    source: { text: string; grams: number | null } | null;
  }[];
}

/** Ingredient macros describe the actual added mass, not the original source mass. */
export function ingredientMacroText(
  nutrients: Record<string, number>,
  grams: number,
): string {
  const macros = [
    { key: 'energy', label: 'Calories', unit: 'kcal' },
    { key: 'protein', label: 'Protein', unit: 'g' },
    { key: 'carbohydrate', label: 'Carbs', unit: 'g' },
    { key: 'fat', label: 'Fat', unit: 'g' },
  ];
  return macros
    .map(({ key, label, unit }) => {
      const amount = nutrients[key];
      const value = amount === undefined ? undefined : (amount * grams) / 100;
      const shown =
        value === undefined || !Number.isFinite(value)
          ? '—'
          : String(Number(value.toFixed(1)));
      return `${label}: ${shown} ${unit}`;
    })
    .join(' · ');
}

/** A recipe serving uses its yield, never the user's last logged portion. */
export function libraryServing(
  food: LibraryFoodDetail,
  recipe: LibraryRecipeDetail | null,
) {
  if (recipe)
    return {
      grams: recipe.cooked_grams / recipe.servings,
      label: 'Per serving',
    };
  const portion =
    food.portions.find((p) => p.is_label_serving) ||
    food.portions.find((p) => !['1g', '1oz', '100g'].includes(p.id));
  return portion
    ? { grams: portion.grams, label: `Per ${portion.name}` }
    : { grams: 100, label: 'Per 100 g (no named serving)' };
}

export function missingRecipeMacros(
  food: LibraryFoodDetail,
  recipe: LibraryRecipeDetail | null,
) {
  if (!recipe || recipe.nutrition_basis === 'exported') return [];
  return requiredRecipeNutrients.filter(
    (key) => !food.nutrients.some((nutrient) => nutrient.key === key),
  );
}
