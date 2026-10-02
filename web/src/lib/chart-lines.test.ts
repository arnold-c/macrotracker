import { describe, expect, it } from 'vitest';
import { pointRuns, withNeighbours } from './chart-lines';

const at = (date: string, value: number | null = 1) => ({ date, value });

describe('chart lines', () => {
  it('keeps the nearest point beyond each window edge', () => {
    const points = [
      at('2026-01-01'),
      at('2026-01-10'),
      at('2026-01-20'),
      at('2026-02-01'),
    ];
    expect(
      withNeighbours(points, '2026-01-05', '2026-01-15').map((p) => p.date),
    ).toEqual(['2026-01-01', '2026-01-10', '2026-01-20']);
  });

  it('keeps a line crossing a window with no points of its own', () => {
    const points = [at('2026-01-01'), at('2026-02-01')];
    expect(withNeighbours(points, '2026-01-05', '2026-01-15')).toEqual(points);
  });

  it('keeps only the latest earlier point when the window is after all data', () => {
    const points = [at('2026-01-01'), at('2026-01-02')];
    expect(
      withNeighbours(points, '2026-02-01', '2026-02-07').map((p) => p.date),
    ).toEqual(['2026-01-02']);
    expect(withNeighbours([], '2026-02-01', '2026-02-07')).toEqual([]);
  });

  it('shows runs of one point as isolated markers', () => {
    const { lines, isolated } = pointRuns([
      at('a'),
      at('b', null),
      at('c'),
      at('d'),
      at('e', null),
    ]);
    expect(lines.map((run) => run.map((p) => p.date))).toEqual([['c', 'd']]);
    expect(isolated.map((p) => p.date)).toEqual(['a']);
  });
});
