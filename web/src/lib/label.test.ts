import { describe, expect, it } from 'vitest';
import { labelToPer100 } from './label';

describe('nutrition label conversion', () => {
  it('scales supplied values and preserves unknown as missing', () => {
    expect(labelToPer100({ energy: '100', sodium: '200', protein: '', fat: '0' }, 40))
      .toEqual({ energy: 250, sodium: 500, fat: 0 });
  });
  it('rejects impossible amounts and serving weights', () => {
    expect(() => labelToPer100({ energy: '10' }, 0)).toThrow();
    expect(() => labelToPer100({ sodium: '-2' }, 40)).toThrow();
    expect(() => labelToPer100({ sodium: 'nan' }, 40)).toThrow();
  });
});
