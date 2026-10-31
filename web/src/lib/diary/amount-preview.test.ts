import { describe, expect, it } from 'vitest';
import { previewNutrients } from './amount-preview';

const entry = {
  grams: 50,
  nutrients: [
    { key: 'energy', amount: 200 },
    { key: 'protein', amount: 10 },
  ],
};
const portions = [
  { id: '1g', name: 'g', grams: 1 },
  { id: 'slice', name: 'slice', grams: 25 },
];

describe('amount edit preview', () => {
  it('scales logged nutrients to the edited weight', () => {
    expect(previewNutrients(entry, portions, 'slice', 3)).toEqual([
      { key: 'energy', amount: 300 },
      { key: 'protein', amount: 15 },
    ]);
    expect(previewNutrients(entry, portions, '1g', 25)[0].amount).toBe(100);
  });
  it('keeps logged nutrients for invalid or unknown amounts', () => {
    for (const [id, quantity] of [
      ['slice', NaN],
      ['slice', 0],
      ['missing', 2],
    ] as const)
      expect(previewNutrients(entry, portions, id, quantity)).toBe(
        entry.nutrients,
      );
    expect(
      previewNutrients({ ...entry, grams: 0 }, portions, 'slice', 2),
    ).toBe(entry.nutrients);
  });
});
