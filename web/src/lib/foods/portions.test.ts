import { describe, expect, it } from 'vitest';
import {
  initialPortion,
  isMassOnly,
  portionChoices,
  portionLabel,
} from './portions';

const portions = [
  { id: 'egg', name: '1 egg (70g)', grams: 70 },
  { id: 'bare', name: '1 oz (28 g)', grams: 28 },
  { id: '1g', name: '1 g', grams: 1 },
  { id: '1oz', name: '1 oz', grams: 28.349_523_125 },
  { id: '100g', name: '100 g', grams: 100 },
];

describe('portion choices', () => {
  it('offers only a duck egg or direct grams, without weight quantities', () => {
    expect(portionChoices(portions).map(portionLabel)).toEqual([
      '1 egg (70g)',
      'g',
      'oz',
    ]);
    expect(initialPortion(portions, 'egg')).toEqual({ id: 'egg', quantity: 1 });
    expect(initialPortion(portions, '100g')).toEqual({
      id: '1g',
      quantity: 100,
    });
    expect(initialPortion(portions, '1oz')).toEqual({ id: '1oz', quantity: 1 });
    expect(initialPortion(portions, 'egg', 2)).toEqual({
      id: 'egg',
      quantity: 2,
    });
    expect(initialPortion(portions, '1g', 175)).toEqual({
      id: '1g',
      quantity: 175,
    });
    expect(initialPortion(portions, '1oz', 2.5)).toEqual({
      id: '1oz',
      quantity: 2.5,
    });
    expect(initialPortion(portions, '100g', 1.75)).toEqual({
      id: '1g',
      quantity: 175,
    });
  });
  it('collapses a measured liquid serving into mL while preserving household measures', () => {
    const liquid = [
      { id: 'bottle', name: '250 mL', grams: 260 },
      { id: 'ml', name: '1 mL', grams: 1.04 },
      { id: 'tsp', name: '1 tsp', grams: 5.2 },
      { id: '1g', name: '1 g', grams: 1 },
      { id: '1oz', name: '1 oz', grams: 28.349_523_125 },
    ];
    expect(portionChoices(liquid).map(portionLabel)).toEqual([
      '1 tsp (5.2 g)',
      'mL',
      'g',
      'oz',
    ]);
    expect(initialPortion(liquid, 'bottle')).toEqual({
      id: 'ml',
      quantity: 250,
    });
  });

  it('recognizes weight-only names but keeps countable servings with gram annotations', () => {
    for (const name of [
      'g',
      'oz',
      '1g',
      '100 g (100g)',
      '1 oz',
      '2 ounces',
      '30 grams cereal',
    ]) {
      expect(isMassOnly(name)).toBe(true);
    }
    for (const name of [
      '1 egg (70g)',
      '1 bar (2 oz)',
      '1 cup (30 g)',
      '1 medium',
    ]) {
      expect(isMassOnly(name)).toBe(false);
    }
  });
});
