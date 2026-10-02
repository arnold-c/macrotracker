import { describe, expect, it } from 'vitest';
import { foodTimeQuery } from './food-time';

describe('food time context', () => {
  it('uses the intended meal rather than the current clock', () => {
    expect(foodTimeQuery('08:30', new Date(2026, 0, 1, 19))).toBe(
      'time=08%3A30',
    );
  });
  it('defaults to the browser local clock', () => {
    expect(foodTimeQuery(undefined, new Date(2026, 0, 1, 19, 5))).toBe(
      'time=19%3A05',
    );
  });
});
