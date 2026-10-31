import { expect, it } from 'vitest';
import { periodChanges } from './chart-change';
import { balanceSeries, expenditureSeries } from '../report-series';
import chart from './TimeChart.svelte?raw';
import weightPage from '../../../routes/weight/+page.svelte?raw';
import programDashboard from '../ProgramDashboard.svelte?raw';

const day = (date: string, kcal: number | null, updated = true) => ({
  date,
  kcal,
  updated,
  intake_kcal: kcal === null ? null : 2000,
  lower50: null,
  upper50: null,
  lower80: null,
  upper80: null,
});

it('measures each estimate from its first to last value in the window', () => {
  const changes = periodChanges(
    [
      {
        label: 'Trend (solid)',
        hoverLabel: 'Trend',
        color: 'red',
        estimate: true,
        points: [
          { date: '2026-01-01', value: 90 },
          { date: '2026-01-02', value: 89.5 },
          { date: '2026-01-03', value: null },
        ],
      },
      {
        label: 'Trend (sparse)',
        hoverLabel: 'Trend',
        color: 'red',
        estimate: true,
        points: [
          { date: '2026-01-03', value: 89.2 },
          { date: '2026-01-05', value: 88.8 },
        ],
      },
      {
        label: 'Scale weight',
        color: 'grey',
        points: [{ date: '2026-01-02', value: 80 }],
      },
    ],
    '2026-01-02',
    '2026-01-04',
  );
  expect(changes).toHaveLength(1);
  expect(changes[0]).toMatchObject({
    label: 'Trend',
    from: { date: '2026-01-02', value: 89.5 },
    to: { date: '2026-01-03', value: 89.2 },
  });
  expect(changes[0].change).toBeCloseTo(-0.3);
});

it('needs two dated estimates to report a change', () => {
  const single = [
    { label: 'E', color: 'x', estimate: true, points: [{ date: '2026-01-01', value: 1 }] },
  ];
  expect(periodChanges(single, '2026-01-01', '2026-01-31')).toEqual([]);
});

it('uses the inferred value, not the step corner, on a carried-to-inferred day', () => {
  const series = expenditureSeries([
    day('2026-01-01', 2400),
    day('2026-01-02', 2400, false),
    day('2026-01-03', 2550),
  ]);
  const [expenditure] = periodChanges(series, '2026-01-01', '2026-01-03');
  expect(expenditure).toMatchObject({ label: 'Inferred expenditure', change: 150 });
});

it('reports only median estimates on report and program charts', () => {
  const labels = (series: Parameters<typeof periodChanges>[0]) =>
    periodChanges(series, '2026-01-01', '2026-01-02').map((c) => c.label);
  const days = [day('2026-01-01', 2400), day('2026-01-02', 2300)];
  expect(labels(expenditureSeries(days))).toEqual(['Inferred expenditure']);
  expect(labels(balanceSeries(days))).toEqual(['Estimated surplus / deficit']);
  expect(chart).toContain('periodChanges(series, start, end)');
  for (const page of [weightPage, programDashboard])
    expect(page.match(/estimate: true/g)).toHaveLength(2);
});
