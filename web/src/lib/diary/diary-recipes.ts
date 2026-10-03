import type { DiaryEntry } from '../api';

export interface RecipeIngredient {
  food_id: string;
  name: string;
  grams: number;
  nutrients: Record<string, number>;
}
export interface RecipeDetails {
  name: string;
  cooked_grams: number;
  ingredients: RecipeIngredient[];
  nutrition_basis: string;
}
export interface DiaryRecipe {
  original_food_id: string;
  modified: boolean;
  recipe: RecipeDetails;
}
export type RecipeMode = 'whole' | 'ingredients';
export interface RecipeDraft {
  ingredients: { food_id: string; name: string; grams: number }[];
  cookedGrams: number;
}

/** Expand recursively at the logged mass, preserving cooking yield in the new draft. */
export async function recipeDraft(
  entries: DiaryEntry[],
  mode: RecipeMode,
  lookup: (foodId: string) => Promise<RecipeDetails | null>,
): Promise<RecipeDraft> {
  async function expand(
    foodId: string,
    name: string,
    grams: number,
    path: string[],
  ): Promise<RecipeDraft['ingredients']> {
    if (mode === 'whole') return [{ food_id: foodId, name, grams }];
    if (path.includes(foodId) || path.length >= 20)
      throw new Error(
        'Recipe ingredients contain a cycle or are nested too deeply.',
      );
    const recipe = await lookup(foodId);
    if (!recipe) return [{ food_id: foodId, name, grams }];
    if (!recipe.ingredients.length)
      throw new Error(
        `No ingredients are available for ${name}. Keep it as a single ingredient instead.`,
      );
    if (!(recipe.cooked_grams > 0))
      throw new Error(`Invalid cooked yield for ${name}.`);
    const ingredients = await Promise.all(
      recipe.ingredients.map((item) =>
        expand(
          item.food_id,
          item.name,
          (item.grams * grams) / recipe.cooked_grams,
          [...path, foodId],
        ),
      ),
    );
    return ingredients.flat();
  }
  const ingredients = await Promise.all(
    entries.map((entry) =>
      expand(entry.food_id, entry.food_name, entry.grams, []),
    ),
  );
  return {
    ingredients: ingredients.flat(),
    cookedGrams: entries.reduce((total, entry) => total + entry.grams, 0),
  };
}

/** Preserve the original raw-to-cooked ratio for the modified serving. */
export function modifiedCookedGrams(
  recipe: RecipeDetails,
  grams: number[],
): number {
  const original = recipe.ingredients.reduce(
    (total, item) => total + item.grams,
    0,
  );
  return (
    (recipe.cooked_grams * grams.reduce((total, amount) => total + amount, 0)) /
    original
  );
}
