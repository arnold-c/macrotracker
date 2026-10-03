import { describe, expect, it } from 'vitest';
import { axisTicks } from './chart-axis';

for (const compact of [false, true]) {
  describe(compact ? 'mobile axis' : 'desktop axis', () => {
    it.each([
      [-73, 151],
      [-100, 0],
      [0, 100],
      [-1, 100],
    ])('labels zero within bounds %s to %s', (min, max) => {
      const ticks = axisTicks(min, max, compact);
      expect(ticks).toContain(0);
      expect(ticks.filter((value) => value === 0)).toHaveLength(1);
      expect(ticks).toHaveLength(compact ? 4 : 5);
      expect(ticks.every((value) => value >= min && value <= max)).toBe(true);
      expect(ticks).toEqual([...ticks].sort((a, b) => b - a));
    });

    it.each([
      [10, 100],
      [-100, -10],
    ])('does not add zero outside bounds %s to %s', (min, max) => {
      expect(axisTicks(min, max, compact)).not.toContain(0);
    });

    it('preserves regularly spaced ticks when zero is already a tick', () => {
      expect(axisTicks(-100, 100, compact)).toEqual(
        compact ? [100, 50, 0, -50] : [100, 50, 0, -50, -100],
      );
    });
  });
}
