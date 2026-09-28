import { expect, it } from 'vitest';
import { buildPortions, GRAMS_PER_OUNCE, parseServingName } from './custom-portions';
import { labelToPer100 } from './label';

it('requires measured density before creating mL/tsp/tbsp/cup equivalents', () => {
  const [serving, ...equivalents] = buildPortions([
    { quantity: 2, label: 'tbsp', weight: 1, weightUnit: 'oz', volumeMl: 30 }
  ]);
  expect(serving).toEqual({ name: '2 tbsp', grams: GRAMS_PER_OUNCE, is_label_serving: true });
  expect(equivalents.map((p) => p.name)).toEqual(['1 mL', '1 tsp', '1 tbsp', '1 cup']);
  expect(equivalents[0].grams).toBeCloseTo(GRAMS_PER_OUNCE / 30);
  expect(equivalents[2].grams).toBeCloseTo(GRAMS_PER_OUNCE / 2);
  expect(equivalents[3].grams).toBeCloseTo(GRAMS_PER_OUNCE * 250 / 30);
  expect(labelToPer100({ energy: '80' }, serving.grams).energy * equivalents[0].grams / 100)
    .toBeCloseTo(80 / 30);
  expect(buildPortions([{ quantity: 1, label: 'can', weight: 200, weightUnit: 'g' }]))
    .toEqual([{ name: '1 can', grams: 200, is_label_serving: true }]);
  expect(buildPortions([{ quantity: 1, label: 'cup', weight: 250, weightUnit: 'g' }])
    .find((p) => p.name === '1 mL')?.grams).toBeCloseTo(1);
});

it('keeps explicit equivalents and supports custom labels', () => {
  const result = buildPortions([
    { quantity: 1, label: 'bottle', weight: 260, weightUnit: 'g', volumeMl: 250 },
    { quantity: 1, label: 'cup', weight: 255, weightUnit: 'g' }
  ]);
  expect(result[0].name).toBe('1 bottle');
  expect(result.find((p) => p.name === '1 cup')?.grams).toBe(255);
  expect(result.find((p) => p.name === '1 mL')?.grams).toBeCloseTo(1.04);
  expect(parseServingName('1/2 cup (125 g)')).toEqual({ quantity: 0.5, label: 'cup' });
});

it('rejects unknown masses and invalid equivalences instead of treating volume as weight', () => {
  expect(() => buildPortions([{ quantity: 1, label: 'tsp', weight: 0, weightUnit: 'g', volumeMl: 5 }])).toThrow();
  expect(() => buildPortions([{ quantity: 1, label: 'cup', weight: 200, weightUnit: 'g', volumeMl: -1 }])).toThrow();
  expect(() => buildPortions([
    { quantity: 1, label: 'can', weight: 200, weightUnit: 'g' },
    { quantity: 1, label: 'can', weight: 250, weightUnit: 'g' }
  ])).toThrow('Duplicate');
});
