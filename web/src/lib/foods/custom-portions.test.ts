import { expect, it } from 'vitest';
import {
  buildPortions,
  GRAMS_PER_OUNCE,
  parseServingName,
} from './custom-portions';
import { labelToPer100 } from './label';
import { portionChoices } from './portions';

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

it('makes a single chip available for logging any count with proportionate nutrition', () => {
  const portions = buildPortions({ quantity: 19, label: 'chips' }, [
    { quantity: 50, label: 'g' },
  ]);
  expect(portions).toEqual([
    { name: '19 chips', grams: 50, is_label_serving: true },
    { name: '1 chip', grams: 50 / 19, is_label_serving: false },
  ]);
  const choices = portionChoices(
    portions.map((portion, index) => ({ ...portion, id: String(index) })),
  );
  const chip = choices.find((portion) => portion.name === '1 chip')!;
  expect(chip).toBeDefined();
  const labelAmounts: Record<string, string> = {
    energy: '250',
    protein: '3',
    sodium: '200',
    fat: '0',
    fibre: '',
  };
  const nutrition = labelToPer100(labelAmounts, portions[0].grams);
  for (const [key, amount] of Object.entries(nutrition)) {
    expect((amount * chip.grams) / 100).toBeCloseTo(
      Number(labelAmounts[key]) / 19,
    );
    expect((amount * chip.grams * 20) / 100).toBeCloseTo(
      (amount * portions[0].grams * 20) / (100 * 19),
    );
  }
  expect(nutrition).not.toHaveProperty('fibre');
});

it('derives single items from equivalent counts as well as the primary serving', () => {
  const portions = buildPortions({ quantity: 50, label: 'g' }, [
    { quantity: 19, label: 'chips' },
    { quantity: 2, label: 'handfuls' },
  ]);
  expect(portions.find((p) => p.name === '1 chip')?.grams).toBeCloseTo(50 / 19);
  expect(portions.find((p) => p.name === '1 handful')?.grams).toBe(25);
  expect(portions[0]).toEqual({
    name: '50 g',
    grams: 50,
    is_label_serving: true,
  });
});

it.each([
  ['scoops', 'scoop'],
  ['pieces', 'piece'],
  ['slices', 'slice'],
  ['sandwiches', 'sandwich'],
  ['berries', 'berry'],
  ['cookies', 'cookie'],
  ['mini chips', 'mini chip'],
  ['fish', 'fish'],
  ['glass', 'glass'],
])('names a single item for %s', (label, singular) => {
  const portions = buildPortions({ quantity: 2, label }, [
    { quantity: 50, label: 'g' },
  ]);
  expect(portions[1].name).toBe(`1 ${singular}`);
});

it('does not duplicate single-item servings or derive mass or volume count portions', () => {
  expect(
    buildPortions({ quantity: 1, label: 'chip' }, [
      { quantity: 3, label: 'g' },
    ]),
  ).toEqual([{ name: '1 chip', grams: 3, is_label_serving: true }]);
  expect(buildPortions({ quantity: 2, label: 'oz' })).toEqual([
    { name: '2 oz', grams: 2 * GRAMS_PER_OUNCE, is_label_serving: true },
  ]);
  const portions = buildPortions({ quantity: 2, label: 'chips' }, [
    { quantity: 2, label: 'chip' },
    { quantity: 6, label: 'g' },
  ]);
  expect(portions.filter((p) => p.name === '1 chip')).toHaveLength(1);
  expect(() =>
    buildPortions({ quantity: 2, label: 'chips' }, [
      { quantity: 1, label: 'chip' },
      { quantity: 6, label: 'g' },
    ]),
  ).toThrow('Conflicting single-item measure');
});

it('rebuilds the single-item portion when editing a saved serving', () => {
  const portions = buildPortions({ quantity: 19, label: 'chips' }, [
    { quantity: 50, label: 'g' },
  ]);
  const serving = parseServingName(portions[0].name);
  expect(
    buildPortions(serving, [{ quantity: portions[0].grams, label: 'g' }]),
  ).toEqual(portions);
  expect(
    buildPortions({ ...serving, quantity: 20 }, [
      { quantity: 50, label: 'g' },
    ])[1].grams,
  ).toBe(2.5);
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
