import { describe, expect, it } from 'vitest';
import { forPortion } from './nutrition';

describe('portion nutrition preview', () => {
  const nutrients = [
    { key: 'energy', amount_per_100g: 120 },
    { key: 'protein', amount_per_100g: 0 },
  ];
  it('scales calories by portion mass and quantity', () => {
    expect(forPortion(nutrients, 'energy', 50 * 2)).toBe(120);
    expect(forPortion(nutrients, 'energy', 50 * 3)).toBe(180);
  });
  it('distinguishes missing nutrition from a reported zero', () => {
    expect(forPortion(nutrients, 'fat', 100)).toBeUndefined();
    expect(forPortion(nutrients, 'protein', 100)).toBe(0);
  });
});
