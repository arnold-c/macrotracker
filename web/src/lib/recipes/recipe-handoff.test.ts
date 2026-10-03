import { expect, it } from 'vitest';
import {
  consumeDiaryRecipe,
  consumeRecipeReview,
  readRecipeDraft,
  writeRecipeDraft,
  writeDescribedIngredients,
  writeDiaryRecipe,
  type RecipeDraft,
} from './recipe-handoff';

function storage() {
  const values = new Map<string, string>();
  return {
    values,
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => { values.set(key, value); },
    removeItem: (key: string) => { values.delete(key); },
  };
}
const ingredient = {
  food_id: 'food', name: 'Reviewed', grams: 75,
  source: { text: 'one original cup', grams: 100 },
  portionId: 'cup', quantity: 0.75,
};
const draft: RecipeDraft<typeof ingredient> = {
  name: 'Recipe', servings: 2, cookedGrams: 120, yieldEdited: true,
  itemLabel: 'taco', itemCount: 4, itemsPerServing: 2,
  ingredients: [ingredient], photoDraftKey: 'owner-verified-idb-key',
  importSource: null, stagingId: 'staged',
  original: { ingredients: 'original cup', nutrients: { energy: 123 } },
};

it('round-trips reviewed amounts, original evidence, yield and photo identity', () => {
  const store = storage();
  writeRecipeDraft(draft, store);
  expect(readRecipeDraft(store)).toEqual(draft);
  // Describe reads without consuming; review consumes both keys exactly once.
  writeDescribedIngredients([ingredient], store);
  expect(consumeRecipeReview(store)).toEqual({ draft, ingredients: [ingredient] });
  expect(consumeRecipeReview(store)).toBeNull();
  expect(store.values.size).toBe(0);
});

it('reads staged empty review and retains legacy diary-array handoffs', () => {
  const store = storage();
  writeDescribedIngredients([], store);
  expect(consumeRecipeReview(store)?.draft.ingredients).toEqual([]);
  store.setItem('recipe-from-diary', JSON.stringify([ingredient]));
  expect(consumeDiaryRecipe(store)).toEqual({ ingredients: [ingredient], cookedGrams: 0 });
  writeDiaryRecipe({ ingredients: [ingredient], cookedGrams: 90 }, store);
  expect(consumeDiaryRecipe(store)).toEqual({ ingredients: [ingredient], cookedGrams: 90 });
  expect(consumeDiaryRecipe(store)).toBeNull();
});

it.each(['not json', 'null', '{}', '[{"food_id":"id","name":"Food","grams":-1}]'])(
  'consumes malformed described handoffs without leaving half a draft: %s', (raw) => {
    const store = storage();
    writeRecipeDraft(draft, store);
    store.setItem('recipe-described', raw);
    expect(() => consumeRecipeReview(store)).toThrow();
    expect(store.values.size).toBe(0);
  },
);

it('rejects malformed metadata, source mass and diary dependencies', () => {
  const store = storage();
  store.setItem('recipe-draft', JSON.stringify({ ...draft, cookedGrams: '120' }));
  expect(() => readRecipeDraft(store)).toThrow('cookedGrams');
  expect(() => writeDescribedIngredients([
    { ...ingredient, source: { text: 'reference', grams: -1 } },
  ], store)).toThrow('ingredient');
  store.setItem('recipe-from-diary', '{"ingredients":null,"cookedGrams":90}');
  expect(() => consumeDiaryRecipe(store)).toThrow();
  expect(consumeDiaryRecipe(store)).toBeNull();
});
