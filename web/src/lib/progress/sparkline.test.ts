import { describe, expect, it } from 'vitest';
import { sparklineSegments } from './sparkline';

describe('sparklineSegments', () => {
  it('keeps missing estimates as gaps rather than zero', () => {
    expect(sparklineSegments([100, null, 200, 300])).toEqual([
      '0,82',
      '200,45 300,8',
    ]);
  });
  it('handles empty, constant and single point series', () => {
    expect(sparklineSegments([null, null])).toEqual([]);
    expect(sparklineSegments([100, 100])).toEqual(['0,45 300,45']);
    expect(sparklineSegments([100])).toEqual(['150,45']);
  });
});
