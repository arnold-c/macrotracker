import { describe, expect, it } from 'vitest';
import { recipeNutrition } from './recipe-nutrition';
import { forPortion } from './nutrition';

describe('recipe draft nutrition', () => {
  const ingredients = [
    { grams: 200, nutrients: [{ key: 'energy', amount_per_100g: 200 }, { key: 'sodium', amount_per_100g: 50 }] },
    { grams: 100, nutrients: [{ key: 'energy', amount_per_100g: 100 }] }
  ];
  it('calculates per 100 g and per serving using the current cooked yield', () => {
    const profile = recipeNutrition(ingredients, 250);
    expect(profile).toEqual([{ key: 'energy', amount_per_100g: 200 }]);
    expect(forPortion(profile, 'energy', 250 / 4)).toBe(125);
    expect(recipeNutrition(ingredients, 500)[0].amount_per_100g).toBe(100);
    expect(recipeNutrition([{ ...ingredients[0], grams: 100 }, ingredients[1]], 250)[0].amount_per_100g).toBe(120);
  });
  it('does not invent nutrition for unmatched, loading or invalid ingredients', () => {
    expect(recipeNutrition([{ grams: 100, nutrients: undefined }], 100)).toEqual([]);
    expect(recipeNutrition([], 100)).toEqual([]);
    expect(recipeNutrition(ingredients, 0)).toEqual([]);
    expect(recipeNutrition([{ ...ingredients[0], grams: NaN }], 100)).toEqual([]);
  });
});
