import { describe, expect, it } from 'vitest';
import { weightTrendLines } from './weight-trend-lines';

const day = (offset: number) => {
  const date = new Date(Date.UTC(2026, 0, 1 + offset));
  return date.toISOString().slice(0, 10);
};

// Ten distinct measurements in the past 14 days means at most four missing.
describe('weight trend coverage', () => {
  it('switches from dotted to solid at 10 days and back after coverage decays', () => {
    const points = Array.from({ length: 27 }, (_, i) => ({
      date: day(i),
      value: 80 - i / 10,
    }));
    const dates = Array.from({ length: 10 }, (_, i) => day(i));
    const { solid, sparse } = weightTrendLines(points, dates);
    expect(sparse[8].value).toBe(points[8].value);
    expect(solid[9].value).toBe(points[9].value);
    expect(solid[8].value).toBe(points[8].value); // shared boundary
    expect(solid[10].value).toBe(points[10].value); // exactly four missing
    expect(sparse[14].value).toBe(points[14].value); // oldest measurement fell out
    expect(sparse[13].value).toBe(points[13].value); // shared boundary
  });

  it('does not count multiple weigh-ins on the same day twice', () => {
    const points = Array.from({ length: 10 }, (_, i) => ({
      date: day(i),
      value: 80,
    }));
    const dates = [...Array.from({ length: 9 }, (_, i) => day(i)), day(0)];
    const { solid, sparse } = weightTrendLines(points, dates);
    expect(solid[9].value).toBeNull();
    expect(sparse[9].value).toBe(80);
  });
});
