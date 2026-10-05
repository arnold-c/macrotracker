import { expect, it } from 'vitest';
import {
  balanceTargetPoints,
  goalBalance,
  type BalanceDay,
} from './balance-target';
import type { ProgramSummary } from './programs';
const program = (
  start: string,
  end: string,
  rate: number,
  percent: number | null = null,
) =>
  ({
    id: start,
    started_on: start,
    ended_on: end,
    report_end: end,
    goal: { rate_kg_week: rate, rate_percent_week: percent },
  }) as ProgramSummary;
const day = (date: string, kg: number | null = null) =>
  ({
    date,
    trend_kg: kg,
    kcal: null,
    intake_kcal: null,
  }) as BalanceDay;
it('uses the historical program with signed loss, gain and maintenance', () => {
  const programs = [
    program('2026-01-01', '2026-01-02', -0.5),
    program('2026-01-03', '2026-01-04', 0.25),
    { ...program('2026-01-05', '2026-01-06', 0), goal: null },
  ];
  expect(goalBalance(day('2026-01-01'), programs)).toBe(-550);
  expect(goalBalance(day('2026-01-03'), programs)).toBe(275);
  expect(goalBalance(day('2026-01-05'), programs)).toBe(0);
  expect(goalBalance(day('2025-12-31'), programs)).toBeNull();
  expect(goalBalance(day('2026-01-07'), programs)).toBeNull();
});
it('percentage rates follow daily causal weight and preserve missing evidence', () => {
  const programs = [program('2026-01-01', '2026-01-31', 0, -0.5)];
  expect(goalBalance(day('2026-01-01', 80), programs)).toBe(-440);
  expect(goalBalance(day('2026-01-02', 70), programs)).toBe(-385);
  expect(goalBalance(day('2026-01-03'), programs)).toBeNull();
  expect(goalBalance(day('2026-01-03', 0), programs)).toBeNull();
  expect(
    goalBalance(day('2026-01-03'), [program('2026-01-01', '2026-01-31', 0, 0)]),
  ).toBe(0);
});
it('steps between programs without diagonal interpolation or filling gaps', () => {
  const programs = [
    program('2026-01-01', '2026-01-01', -0.5),
    program('2026-01-02', '2026-01-02', 0.5),
  ];
  expect(
    balanceTargetPoints(
      [day('2026-01-01'), day('2026-01-02'), day('2026-01-03')],
      programs,
    ),
  ).toEqual([
    { date: '2026-01-01', value: -550 },
    { date: '2026-01-02', value: -550, marker: false },
    { date: '2026-01-02', value: 550 },
    { date: '2026-01-03', value: null },
  ]);
});
