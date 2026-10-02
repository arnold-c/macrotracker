import { describe, expect, it } from 'vitest';
import { customFoodImportDraft } from './custom-food-import';
import { buildPortions } from './custom-portions';
import { labelToPer100 } from './label';

describe('custom food workbook correction', () => {
  it('prefills exported serving totals without dividing by the serving quantity', () => {
    const original = {
      name: 'Bread',
      grams: 60,
      servings: 2,
      serving: 'slice',
      nutrients: { energy: 150, protein: 0 },
    };
    const draft = customFoodImportDraft(original);
    expect(draft.serving).toEqual({ quantity: 2, label: 'slice' });
    expect(draft.equivalents).toEqual([{ quantity: 60, label: 'g' }]);
    expect(draft.values).toEqual({ energy: '150', protein: '0' });
    expect(
      labelToPer100(
        draft.values,
        buildPortions(draft.serving, draft.equivalents)[0].grams,
      ),
    ).toEqual({ energy: 250, protein: 0 });
    draft.values.energy = '200';
    expect(original.nutrients.energy).toBe(150);
  });
  it('keeps missing mass and nutrients unknown for manual correction', () => {
    const draft = customFoodImportDraft({
      name: 'Soup',
      grams: null,
      servings: 1,
      serving: '',
      nutrients: { energy: 100 },
    });
    expect(draft.serving.label).toBe('serving');
    expect(draft.equivalents[0].quantity).toBe(0);
    expect(draft.values.protein).toBeUndefined();
  });
  it('does not add an equivalent mass when the exported serving is already a weight', () => {
    const draft = customFoodImportDraft({
      name: 'Rice',
      grams: 100,
      servings: 100,
      serving: 'g',
      nutrients: { energy: 120 },
    });
    expect(draft.equivalents).toEqual([]);
    expect(buildPortions(draft.serving, draft.equivalents)[0].grams).toBe(100);
  });
});
