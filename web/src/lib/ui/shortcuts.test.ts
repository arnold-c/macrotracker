import { describe, expect, it } from 'vitest';
import { shortcut, chartRanges } from './shortcuts';
describe('contextual keyboard shortcuts', () => {
  it('preserves the selected diary date for logging', () => {
    expect(shortcut('A', '/diary', '2026-01-02')).toBe('/foods?date=2026-01-02');
    expect(shortcut('d', '/diary', '2026-01-02')).toBe('/describe?date=2026-01-02');
    expect(shortcut('t', '/diary', '')).toBe('/diary');
    expect(shortcut('w', '/diary', '')).toBe('/weight/new');
  });
  it('uses report navigation only within progress', () => {
    expect(shortcut('w', '/balance', '')).toBe('/weight');
    expect(shortcut('c', '/macros', '')).toBe('/balance');
    expect(shortcut('a', '/foods', '')).toBeNull();
    expect(chartRanges).toEqual(['1W', '2W', '1M', '3M', '6M', '1Y', 'All time']);
  });
});
