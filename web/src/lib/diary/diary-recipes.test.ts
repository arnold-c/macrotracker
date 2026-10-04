import { describe, expect, it, vi } from 'vitest';
import type { DiaryEntry } from '../api';
import {
  modifiedCookedGrams,
  recipeDraft,
  type RecipeDetails,
} from './diary-recipes';

const entry = (food_id: string, grams: number): DiaryEntry => ({
  id: food_id,
  food_id,
  food_name: food_id,
  brand: null,
  portion_id: '1g',
  portion_name: '1 g',
  quantity: grams,
  grams,
  eaten_at: '2026-01-01T12:00:00Z',
  local_date: '2026-01-01',
  time_zone: 'UTC',
  nutrients: [],
});
const recipe: RecipeDetails = {
  name: 'Cooked recipe',
  cooked_grams: 100,
  nutrition_basis: 'ingredients',
  ingredients: [
    { food_id: 'beans', name: 'Beans', grams: 100, nutrients: { energy: 100 } },
    { food_id: 'rice', name: 'Rice', grams: 100, nutrients: { energy: 200 } },
  ],
};

describe('recipe drafts from diary selections', () => {
  it('keeps a recipe or saved one-time variant as a single ingredient without refetching it', async () => {
    const lookup = vi.fn();
    const draft = await recipeDraft(
      [entry('original', 50), entry('saved-variant', 25)],
      'whole',
      lookup,
    );
    expect(draft).toEqual({
      ingredients: [
        { food_id: 'original', name: 'original', grams: 50 },
        { food_id: 'saved-variant', name: 'saved-variant', grams: 25 },
      ],
      cookedGrams: 75,
    });
    expect(lookup).not.toHaveBeenCalled();
  });
  it('scales ingredients by the logged cooked mass while keeping the cooked yield separate', async () => {
    const draft = await recipeDraft(
      [entry('recipe', 25), entry('food', 10)],
      'ingredients',
      async (id) => (id === 'recipe' ? recipe : null),
    );
    expect(draft).toEqual({
      ingredients: [
        { food_id: 'beans', name: 'Beans', grams: 25 },
        { food_id: 'rice', name: 'Rice', grams: 25 },
        { food_id: 'food', name: 'food', grams: 10 },
      ],
      cookedGrams: 35,
    });
  });
  it('uses the ingredients and quantities of the saved one-time variant', async () => {
    const variant = {
      ...recipe,
      cooked_grams: 25,
      ingredients: [{ ...recipe.ingredients[0], grams: 50 }],
    };
    const draft = await recipeDraft(
      [entry('variant', 50)],
      'ingredients',
      async (id) => (id === 'variant' ? variant : null),
    );
    expect(draft.ingredients).toEqual([
      { food_id: 'beans', name: 'Beans', grams: 100 },
    ]);
    expect(draft.cookedGrams).toBe(50);
  });
  it('expands nested recipes at each cooking ratio', async () => {
    const outer = {
      ...recipe,
      ingredients: [
        { food_id: 'inner', name: 'Inner', grams: 50, nutrients: {} },
      ],
    };
    const lookup = async (id: string) =>
      id === 'outer' ? outer : id === 'inner' ? recipe : null;
    const draft = await recipeDraft(
      [entry('outer', 50)],
      'ingredients',
      lookup,
    );
    expect(draft.ingredients.map((item) => item.grams)).toEqual([25, 25]);
  });
  it('rejects cycles and unavailable ingredient lists instead of silently losing foods', async () => {
    const cycle = {
      ...recipe,
      ingredients: [
        { food_id: 'cycle', name: 'Cycle', grams: 100, nutrients: {} },
      ],
    };
    await expect(
      recipeDraft([entry('cycle', 100)], 'ingredients', async () => cycle),
    ).rejects.toThrow('cycle');
    await expect(
      recipeDraft([entry('empty', 100)], 'ingredients', async () => ({
        ...recipe,
        ingredients: [],
      })),
    ).rejects.toThrow('No ingredients');
  });
  it('does not turn API failures into non-recipe ingredients', async () => {
    await expect(
      recipeDraft([entry('recipe', 100)], 'ingredients', async () => {
        throw new Error('Network failed');
      }),
    ).rejects.toThrow('Network failed');
  });
});

describe('one-time cooking yield', () => {
  it('preserves the raw-to-cooked ratio when quantities change or ingredients are removed', () => {
    expect(modifiedCookedGrams(recipe, [50])).toBe(25);
    expect(modifiedCookedGrams(recipe, [200, 200])).toBe(200);
  });
});
