import { expect, it } from 'vitest';
import { describedIngredient } from './described-ingredient';
import { describedSelection } from '../foods/serving-lookup';

const portions = [
  { id: 'serving', name: '1 serving', grams: 55 },
  { id: '1g', name: '1 g', grams: 1 },
  { id: '1oz', name: '1 oz', grams: 28.349523125 },
];
const food = { id: 'bread', name: 'Focaccia', brand: null };

it('selects every described gram amount rather than the default serving', () => {
  for (const grams of [150, 70, 10, 10, 20, 40]) {
    const selection = describedSelection(portions, {
      quantity: grams,
      label: 'g',
    });
    expect(selection).toEqual({ portionId: '1g', quantity: grams });
    const ingredient = describedIngredient(
      { source_text: `${grams}g ingredient`, source_grams: grams },
      food,
      selection!.quantity *
        portions.find((portion) => portion.id === selection!.portionId)!.grams,
    );
    expect(ingredient.grams).toBe(grams);
    expect(ingredient.source.grams).toBe(grams);
  }
});

it('keeps original text and explicit mass through recipe handoff and food/amount edits', () => {
  const source = { source_text: '150g foccacia', source_grams: 150 };
  const ingredient = describedIngredient(
    source,
    { ...food, id: 'replacement' },
    170,
  );
  const handoff = JSON.parse(JSON.stringify(ingredient));
  expect(handoff).toEqual({
    food_id: 'replacement',
    name: 'Focaccia',
    brand: null,
    grams: 170,
    source: { text: '150g foccacia', grams: 150 },
  });
  expect(source).toEqual({ source_text: '150g foccacia', source_grams: 150 });
});

it('does not present a selected household portion weight as an explicit input weight', () => {
  expect(
    describedIngredient(
      { source_text: 'two eggs', source_grams: null },
      food,
      100,
    ).source,
  ).toEqual({ text: 'two eggs', grams: null });
});
