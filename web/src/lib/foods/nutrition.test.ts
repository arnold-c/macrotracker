import { describe, expect, it } from 'vitest';
import { forPortion, mainMacroDisplay, recipeMacroDisplay } from './nutrition';

it('shares the exact display keys, labels and units used for recipe review', () => {
  expect(recipeMacroDisplay).toEqual([
    { key: 'energy', label: 'Calories', unit: 'kcal' },
    { key: 'protein', label: 'Protein', unit: 'g' },
    { key: 'carbohydrate', label: 'Carbs', unit: 'g' },
    { key: 'fat', label: 'Fat', unit: 'g' },
    { key: 'fibre', label: 'Fibre', unit: 'g' },
    { key: 'sugars', label: 'Sugars', unit: 'g' },
  ]);
  expect(recipeMacroDisplay.slice(0, 4)).toEqual(mainMacroDisplay);
});

describe('portion nutrition preview', () => {
  const nutrients = [
    { key: 'energy', amount_per_100g: 120 },
    { key: 'protein', amount_per_100g: 0 },
  ];
  it('scales calories by portion mass and quantity', () => {
    expect(forPortion(nutrients, 'energy', 50 * 2)).toBe(120);
    expect(forPortion(nutrients, 'energy', 50 * 3)).toBe(180);
  });
  it('distinguishes missing nutrition from a reported zero', () => {
    expect(forPortion(nutrients, 'fat', 100)).toBeUndefined();
    expect(forPortion(nutrients, 'protein', 100)).toBe(0);
  });
});
