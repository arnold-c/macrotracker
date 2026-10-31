import { afterEach, expect, it, vi } from 'vitest';
import {
  defaultOverviewRange,
  inOverviewRange,
  overviewRangeLabels,
  readOverviewRange,
  saveOverviewRange,
} from './overview-range';
import { chartRanges } from './charts/chart-ranges';
import dashboard from './ProgressDashboard.svelte?raw';

const storage = (initial: Record<string, string> = {}) => {
  const values = new Map(Object.entries(initial));
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => values.set(key, value),
  });
  return values;
};
afterEach(() => vi.unstubAllGlobals());

it('offers the same periods as the report charts', () => {
  expect(Object.keys(overviewRangeLabels)).toEqual([...chartRanges]);
  expect(dashboard).toContain('{#each chartRanges as option}');
});

it('remembers the chosen period across sessions', () => {
  storage();
  expect(readOverviewRange()).toBe(defaultOverviewRange);
  saveOverviewRange('1Y');
  expect(readOverviewRange()).toBe('1Y');
  expect(dashboard).toContain('range = readOverviewRange()');
  expect(dashboard).toContain('saveOverviewRange(option)');
});

it('falls back to the default for unknown or unavailable storage', () => {
  storage({ 'progress-overview-range-v1': 'Custom' });
  expect(readOverviewRange()).toBe(defaultOverviewRange);
  vi.stubGlobal('localStorage', {
    getItem: () => {
      throw new Error('blocked');
    },
    setItem: () => {
      throw new Error('blocked');
    },
  });
  expect(readOverviewRange()).toBe(defaultOverviewRange);
  expect(() => saveOverviewRange('1W')).not.toThrow();
});

it('keeps points within the period ending today', () => {
  const points = ['2026-01-01', '2026-01-24', '2026-01-25', '2026-01-31'].map(
    (date) => ({ date }),
  );
  expect(inOverviewRange(points, '1W', '2026-01-31')).toEqual([
    { date: '2026-01-25' },
    { date: '2026-01-31' },
  ]);
  expect(inOverviewRange(points, 'All time', '2026-01-31')).toBe(points);
});
