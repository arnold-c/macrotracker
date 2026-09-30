import { describe, expect, it } from 'vitest';
import { libraryServing, missingRecipeMacros, type LibraryRecipeDetail } from './library-view';
import { toggleLibraryView } from './library';

const recipe: LibraryRecipeDetail = { cooked_grams: 1200, servings: 4, nutrition_basis: 'ingredients',
  ingredients: [], export_notes: '', import_source: null, reference_url: null };

describe('inline library views', () => {
  it('opens by name, keeps other views open, and hides on the second click', () => {
    const opened = toggleLibraryView([], 'recipe');
    expect(opened).toEqual(['recipe']);
    expect(toggleLibraryView(opened, 'recipe')).toEqual([]);
    expect(toggleLibraryView(toggleLibraryView(opened, 'food'), 'recipe')).toEqual(['food']);
  });
  it('uses recipe yield or the labelled serving, not virtual grams or the last logged amount', () => {
    const food = { nutrients: [], portions: [
      { id: '1g', name: '1 g', grams: 1 },
      { id: 'slice', name: '1 slice', grams: 30 },
      { id: 'serving', name: '2 slices', grams: 60, is_label_serving: true }
    ] };
    expect(libraryServing(food, recipe)).toEqual({ grams: 300, label: 'Per serving' });
    expect(libraryServing(food, null)).toEqual({ grams: 60, label: 'Per 2 slices' });
    expect(libraryServing({ nutrients: [], portions: [food.portions[0]] }, null)).toEqual({ grams: 100, label: 'Per 100 g (no named serving)' });
  });
  it('warns for missing core recipe macros but preserves exported nutrition', () => {
    const food = { nutrients: [{ key: 'energy', amount_per_100g: 100 }], portions: [] };
    expect(missingRecipeMacros(food, recipe)).toEqual(['protein', 'carbohydrate', 'fat']);
    expect(missingRecipeMacros(food, { ...recipe, nutrition_basis: 'exported' })).toEqual([]);
    expect(missingRecipeMacros(food, null)).toEqual([]);
  });
});
