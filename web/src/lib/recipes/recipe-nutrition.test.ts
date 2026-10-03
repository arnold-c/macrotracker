import { describe, expect, it } from 'vitest';
import { ingredientNutritionIssues, recipeNutrition } from './recipe-nutrition';
import { forPortion } from '../foods/nutrition';
import examples from './recipe-nutrition-examples.json';

it.each(examples)('matches shared Rust derivation examples: $name', (example) => {
  const profile = recipeNutrition(example.ingredients.map((item) => ({
    grams: item.grams,
    nutrients: Object.entries(item.nutrients)
      .filter(([, value]) => value !== undefined)
      .map(([key, value]) => ({ key, amount_per_100g: value as number })),
  })), example.cooked_grams);
  expect(profile.map(({ key }) => key).sort()).toEqual(Object.keys(example.expected).sort());
  for (const [key, expected] of Object.entries(example.expected))
    expect(forPortion(profile, key, 100)).toBeCloseTo(expected as number, 10);
});

describe('ingredient nutrition issues', () => {
  const nutrients = [
    { key: 'energy', label: 'Calories' },
    { key: 'protein', label: 'Protein' },
  ];
  it('names ingredients with no nutrition or partially missing nutrition', () => {
    const issues = ingredientNutritionIssues(
      [
        { name: 'Spice mix', foodId: 'spice', nutrients: [] },
        {
          name: 'Filling',
          foodId: 'filling',
          nutrients: [{ key: 'energy', amount_per_100g: 100 }],
        },
        {
          name: 'Complete',
          foodId: 'complete',
          nutrients: [
            { key: 'energy', amount_per_100g: 0 },
            { key: 'protein', amount_per_100g: 0 },
          ],
        },
      ],
      nutrients,
    );
    expect(issues).toHaveLength(2);
    expect(issues[0].name).toBe('Spice mix');
    expect(issues[0].message).toContain('No nutrition information');
    expect(issues[1].name).toBe('Filling');
    expect(issues[1].message).toContain('Missing protein');
  });
  it('distinguishes unmatched, loading and failed ingredients from missing nutrients', () => {
    const issues = ingredientNutritionIssues(
      [
        { name: 'Unmatched spice', foodId: '', nutrients: undefined },
        { name: 'Loading filling', foodId: 'filling', nutrients: undefined },
        {
          name: 'Failed sauce',
          foodId: 'sauce',
          nutrients: undefined,
          failed: true,
        },
      ],
      nutrients,
    );
    expect(issues.map((issue) => issue.message)).toEqual([
      expect.stringContaining('No catalogue match'),
      expect.stringContaining('still loading'),
      expect.stringContaining('Could not load'),
    ]);
  });
  it('clears warnings when a replacement supplies the missing data', () => {
    expect(
      ingredientNutritionIssues(
        [
          {
            name: 'Replacement',
            foodId: 'new',
            nutrients: [
              { key: 'energy', amount_per_100g: 100 },
              { key: 'protein', amount_per_100g: 10 },
            ],
          },
        ],
        nutrients,
      ),
    ).toEqual([]);
  });
});

describe('recipe draft nutrition', () => {
  const mainMacros = [
    { key: 'protein', amount_per_100g: 10 },
    { key: 'carbohydrate', amount_per_100g: 20 },
    { key: 'fat', amount_per_100g: 5 },
  ];
  const ingredients = [
    {
      grams: 200,
      nutrients: [
        { key: 'energy', amount_per_100g: 200 },
        ...mainMacros,
        { key: 'sodium', amount_per_100g: 50 },
      ],
    },
    {
      grams: 100,
      nutrients: [{ key: 'energy', amount_per_100g: 100 }, ...mainMacros],
    },
  ];
  it('calculates per 100 g and per serving using the current cooked yield', () => {
    const profile = recipeNutrition(ingredients, 250);
    expect(forPortion(profile, 'energy', 100)).toBe(200);
    expect(forPortion(profile, 'sodium', 100)).toBeUndefined();
    expect(forPortion(profile, 'fibre', 100)).toBe(0);
    expect(forPortion(profile, 'sugars', 100)).toBe(0);
    expect(forPortion(profile, 'energy', 250 / 4)).toBe(125);
    expect(recipeNutrition(ingredients, 500)[0].amount_per_100g).toBe(100);
    expect(
      recipeNutrition(
        [{ ...ingredients[0], grams: 100 }, ingredients[1]],
        250,
      )[0].amount_per_100g,
    ).toBe(120);
  });
  it.each(['energy', 'protein', 'carbohydrate', 'fat'])(
    'blocks all totals when an ingredient lacks %s',
    (key) => {
      expect(
        recipeNutrition(
          [
            ingredients[0],
            {
              ...ingredients[1],
              nutrients: ingredients[1].nutrients.filter((n) => n.key !== key),
            },
          ],
          250,
        ),
      ).toEqual([]);
    },
  );
  it('sums optional macros even if only a later ingredient reports them', () => {
    const profile = recipeNutrition(
      [
        ingredients[0],
        {
          ...ingredients[1],
          nutrients: [
            ...ingredients[1].nutrients,
            { key: 'fibre', amount_per_100g: 5 },
            { key: 'sugars', amount_per_100g: 10 },
          ],
        },
      ],
      250,
    );
    expect(forPortion(profile, 'fibre', 100)).toBe(2);
    expect(forPortion(profile, 'sugars', 100)).toBe(4);
  });
  it('does not invent nutrition for unmatched, loading or invalid ingredients', () => {
    expect(
      recipeNutrition([{ grams: 100, nutrients: undefined }], 100),
    ).toEqual([]);
    expect(recipeNutrition([], 100)).toEqual([]);
    expect(recipeNutrition(ingredients, 0)).toEqual([]);
    expect(recipeNutrition([{ ...ingredients[0], grams: NaN }], 100)).toEqual(
      [],
    );
  });
});
