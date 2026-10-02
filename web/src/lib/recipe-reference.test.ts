import { describe, expect, it } from 'vitest';
import { matchingLine, referenceLines } from './recipe-reference';

describe('recipe reference', () => {
  const lines = referenceLines(
    'seasoning (1 tsp)\r\nshredded parmesan cheese (0.5 ounce)\r\nbrussel sprouts (48 oz)\r\nsalmon (14 oz)\r\n',
  );
  it('splits Windows-style ingredient lines', () =>
    expect(lines).toHaveLength(4));
  it('finds the imported quantity for each AI item by name', () => {
    expect(matchingLine(lines, 'brussels sprout', 0, 4)).toBe(
      'brussel sprouts (48 oz)',
    );
    expect(matchingLine(lines, 'parmesan cheese', 1, 4)).toBe(
      'shredded parmesan cheese (0.5 ounce)',
    );
    expect(matchingLine(lines, 'salmon fillet', 2, 4)).toBe('salmon (14 oz)');
  });
  it('falls back to position only when line and item counts agree', () => {
    expect(matchingLine(lines, 'zzz', 3, 4)).toBe('salmon (14 oz)');
    expect(matchingLine(lines, 'zzz', 0, 5)).toBeUndefined();
  });
});
