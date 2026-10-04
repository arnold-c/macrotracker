import { expect, it } from 'vitest';
import { balanceSeries, expenditureSeries } from './report-series';
const points = [
  {
    date: '2026-01-01',
    kcal: 2400,
    updated: true,
    intake_kcal: 2000,
    lower50: 2300,
    upper50: 2500,
    lower80: 2200,
    upper80: 2600,
  },
  {
    date: '2026-01-02',
    kcal: 2400,
    updated: false,
    intake_kcal: null,
    lower50: 2250,
    upper50: 2550,
    lower80: 2100,
    upper80: 2700,
  },
];
it('shares interval and carried-estimate series across program and main reports', () => {
  const series = expenditureSeries(points);
  expect(series[2].points[1].value).toBe(2400);
  expect(series[1].band?.[1]).toEqual({
    date: '2026-01-02',
    lower: 2100,
    upper: 2700,
  });
  const balance = balanceSeries(points);
  expect(balance[0].points[0].value).toBe(-400);
  expect(balance[0].band?.[0]).toEqual({
    date: '2026-01-01',
    lower: -600,
    upper: -200,
  });
  expect(balance[1].points[1].value).toBeNull();
});
it('marks only the inferred estimate on a carried-to-inferred step day', () => {
  const step = expenditureSeries([
    points[1],
    { ...points[0], date: '2026-01-03', kcal: 2500 },
  ]);
  expect(
    step[1].points
      .filter((p) => p.date === '2026-01-03')
      .map((p) => [p.value, 'marker' in p ? p.marker : true]),
  ).toEqual([
    [2400, false],
    [2500, true],
  ]);
});
