import { expect, it } from 'vitest';
import {
  buildPortions,
  GRAMS_PER_OUNCE,
  parseServingName,
} from './custom-portions';
import { labelToPer100 } from './label';

it('pairs a serving with simple mass and volume equivalents without assuming density', () => {
  const [serving, ...equivalents] = buildPortions(
    { quantity: 1, label: 'can' },
    [
      { quantity: 1, label: 'oz' },
      { quantity: 30, label: 'mL' },
    ],
  );
  expect(serving).toEqual({
    name: '1 can',
    grams: GRAMS_PER_OUNCE,
    is_label_serving: true,
  });
  expect(equivalents.map((p) => p.name)).toEqual([
    '30 mL',
    '1 mL',
    '1 tsp',
    '1 tbsp',
    '1 cup',
  ]);
  expect(equivalents[1].grams).toBeCloseTo(GRAMS_PER_OUNCE / 30);
  expect(equivalents[3].grams).toBeCloseTo(GRAMS_PER_OUNCE / 2);
  expect(equivalents[4].grams).toBeCloseTo((GRAMS_PER_OUNCE * 250) / 30);
  expect(
    (labelToPer100({ energy: '80' }, serving.grams).energy *
      equivalents[1].grams) /
      100,
  ).toBeCloseTo(80 / 30);
  expect(buildPortions({ quantity: 100, label: 'g' })).toEqual([
    { name: '100 g', grams: 100, is_label_serving: true },
  ]);
});

it('supports custom labels and derives metric volumes from tsp, tbsp, or cup', () => {
  const portions = buildPortions({ quantity: 2, label: 'scoops' }, [
    { quantity: 28, label: 'g' },
    { quantity: 2, label: 'tbsp' },
    { quantity: 1, label: 'portion' },
  ]);
  expect(portions.find((p) => p.name === '1 portion')?.grams).toBe(28);
  expect(portions.find((p) => p.name === '1 mL')?.grams).toBeCloseTo(28 / 30);
  expect(portions.find((p) => p.name === '1 cup')?.grams).toBeCloseTo(
    (28 * 250) / 30,
  );
  expect(parseServingName('1/2 cup (125 g)')).toEqual({
    quantity: 0.5,
    label: 'cup',
  });
});

it('requires a mass and rejects conflicting equivalents', () => {
  expect(() => buildPortions({ quantity: 1, label: 'tsp' })).toThrow('weight');
  expect(() =>
    buildPortions({ quantity: 1, label: 'can' }, [{ quantity: 0, label: 'g' }]),
  ).toThrow('positive');
  expect(() =>
    buildPortions({ quantity: 1, label: 'can' }, [
      { quantity: 200, label: 'g' },
      { quantity: 9, label: 'oz' },
    ]),
  ).toThrow('Equivalent weights');
  expect(() =>
    buildPortions({ quantity: 1, label: 'can' }, [
      { quantity: 200, label: 'g' },
      { quantity: 250, label: 'mL' },
      { quantity: 1, label: 'tsp' },
    ]),
  ).toThrow('Equivalent volumes');
  expect(() =>
    buildPortions({ quantity: 1, label: 'can' }, [
      { quantity: 200, label: 'g' },
      { quantity: 1, label: 'can' },
    ]),
  ).toThrow('Duplicate');
});
