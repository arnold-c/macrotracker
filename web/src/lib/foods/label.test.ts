import { describe, expect, it } from 'vitest';
import { applyLabelNutrients, labelToPer100 } from './label';

describe('nutrition label conversion', () => {
  it('fills dictated nutrients without clearing unmentioned or unknown fields', () => {
    const original = { energy: '150', protein: '', sodium: '200', fat: '5' };
    const filled = applyLabelNutrients(original, { protein: 10, fat: 0 });
    expect(filled).toEqual({
      energy: '150',
      protein: '10',
      sodium: '200',
      fat: '0',
    });
    expect(original.fat).toBe('5');
    expect(labelToPer100(filled, 50)).toEqual({
      energy: 300,
      protein: 20,
      sodium: 400,
      fat: 0,
    });
  });
  it('supports micronutrients and preserves blank unknowns', () => {
    expect(
      applyLabelNutrients(
        { protein: '', energy: '100' },
        { vitamin_d: 2.5, sodium: 120 },
      ),
    ).toEqual({ protein: '', energy: '100', vitamin_d: '2.5', sodium: '120' });
  });
  it('scales supplied values and preserves unknown as missing', () => {
    expect(
      labelToPer100(
        { energy: '100', sodium: '200', protein: '', fat: '0' },
        40,
      ),
    ).toEqual({ energy: 250, sodium: 500, fat: 0 });
  });
  it('rejects impossible amounts and serving weights', () => {
    expect(() => labelToPer100({ energy: '10' }, 0)).toThrow();
    expect(() => labelToPer100({ sodium: '-2' }, 40)).toThrow();
    expect(() => labelToPer100({ sodium: 'nan' }, 40)).toThrow();
  });
});
