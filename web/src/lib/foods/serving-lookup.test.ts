import { expect, it } from 'vitest';
import { buildPortions } from './custom-portions';
import {
  copyPortions,
  describedSelection,
  recordedSelection,
  selectedMeasure,
  volumeUnit,
} from './serving-lookup';

const portions = [
  { id: 'tablespoon', name: '1 tbsp', grams: 8.4 },
  { id: 'teaspoons', name: '2 tsp', grams: 5.6 },
  { id: '1g', name: '1 g', grams: 1 },
];

it('normalizes full volume units without confusing tsp and tbsp', () => {
  expect(volumeUnit('teaspoons')).toBe('tsp');
  expect(volumeUnit('Tablespoons')).toBe('tbsp');
  expect(volumeUnit('millilitres')).toBe('mL');
  expect(volumeUnit('piece')).toBeNull();
  expect(volumeUnit('tsp (5 mL)')).toBe('tsp');
  expect(
    describedSelection(
      [{ id: 'banana', name: '1 medium (18 cm)', grams: 118 }],
      { quantity: 2, label: 'medium' },
    ),
  ).toEqual({ portionId: 'banana', quantity: 2 });
  expect(
    describedSelection(portions, { quantity: 2, label: 'teaspoons' }),
  ).toEqual({ portionId: 'teaspoons', quantity: 1 });
  expect(describedSelection(portions, { quantity: 2, label: 'tbsp' })).toEqual({
    portionId: 'tablespoon',
    quantity: 2,
  });
  expect(
    describedSelection(portions.slice(0, 1), { quantity: 2, label: 'tsp' }),
  ).toBeNull();
  expect(describedSelection(portions, { quantity: 8, label: 'grams' })).toEqual(
    { portionId: '1g', quantity: 8 },
  );
});

it('selects recorded source units, scaling only exact unit multiples', () => {
  const withVolume = [
    ...portions,
    { id: 'ml', name: '100 ml', grams: 103 },
    { id: '1oz', name: '1 oz', grams: 28.35 },
  ];
  expect(
    recordedSelection(withVolume, { quantity: 1.5, label: 'tbsp' }, 0),
  ).toEqual({ portionId: 'tablespoon', quantity: 1.5 });
  expect(recordedSelection(withVolume, { quantity: 0.2, label: 'kg' }, 0)).toEqual(
    { portionId: '1g', quantity: 200 },
  );
  expect(recordedSelection(withVolume, { quantity: 0.5, label: 'L' }, 0)).toEqual(
    { portionId: 'ml', quantity: 5 },
  );
  expect(recordedSelection(withVolume, { quantity: 1, label: 'lbs' }, 0)).toEqual(
    { portionId: '1oz', quantity: 16 },
  );
  // No equivalent: keep any explicit source grams rather than guessing.
  expect(recordedSelection(withVolume, { quantity: 1, label: 'cup' }, 0)).toEqual(
    { portionId: '1g', quantity: 0 },
  );
  expect(recordedSelection(withVolume, null, 150)).toEqual({
    portionId: '1g',
    quantity: 150,
  });
});

it('restores the currently selected household amount for inline conversion adjustment', () => {
  expect(selectedMeasure(portions, 'teaspoons', 1.5)).toEqual({
    quantity: 3,
    label: 'tsp',
  });
  expect(selectedMeasure(portions, '1g', 100)).toBeUndefined();
  expect(selectedMeasure(portions, 'missing', 1)).toBeUndefined();
});

it('uses the researched amount rather than a fallback mass', () => {
  const added = buildPortions({ quantity: 2, label: 'tsp' }, [
    { quantity: 5.6, label: 'g' },
  ]);
  const saved = added.map((p, i) => ({ ...p, id: String(i) }));
  const selected = describedSelection(saved, { quantity: 2, label: 'tsp' })!;
  expect(
    saved.find((p) => p.id === selected.portionId)!.grams * selected.quantity,
  ).toBeCloseTo(5.6);
  expect(added.find((p) => p.name === '1 tbsp')?.grams).toBeCloseTo(8.4);
  expect(added.find((p) => p.name === '1 cup')?.grams).toBeCloseTo(140);
});

it('replaces contradictory old volumes, preserves count measures and omits virtual masses', () => {
  const added = buildPortions({ quantity: 1, label: 'tsp' }, [
    { quantity: 2.8, label: 'g' },
  ]);
  const copied = copyPortions(added, [
    ...portions,
    { id: 'oldcup', name: '2 cups', grams: 999 },
    { id: 'scoop', name: '1 scoop', grams: 12 },
  ]);
  expect(
    copied.some(
      (p) => p.name === '2 cups' || p.name === '2 tsp' || p.name === '1 g',
    ),
  ).toBe(false);
  expect(copied.find((p) => p.name === '1 tbsp')?.grams).toBeCloseTo(8.4);
  expect(copied.find((p) => p.name === '1 scoop')).toEqual({
    name: '1 scoop',
    grams: 12,
    is_label_serving: false,
  });
});
