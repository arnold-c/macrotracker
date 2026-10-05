import type { ExpenditureDay } from './deficit';
import type { ProgramSummary } from './programs';

// Same energy-equivalent convention as tracker_core::targets::weekly_targets.
const kcalPerKg = 7700;
export type BalanceDay = ExpenditureDay & { trend_kg?: number | null };

/** Planned balance, independent of logged intake and expenditure uncertainty. */
export function goalBalance(
  day: BalanceDay,
  programs: ProgramSummary[],
): number | null {
  const program = programs.findLast(
    (program) =>
      program.started_on <= day.date &&
      day.date <= program.report_end &&
      (program.ended_on === null || day.date <= program.ended_on),
  );
  if (!program) return null;
  const goal = program.goal;
  if (!goal) return 0;
  const rate =
    goal.rate_percent_week === null
      ? goal.rate_kg_week
      : day.trend_kg != null && day.trend_kg > 0
        ? (day.trend_kg * goal.rate_percent_week) / 100
        : goal.rate_percent_week === 0
          ? 0
          : null;
  return rate !== null && Number.isFinite(rate) ? (rate * kcalPerKg) / 7 : null;
}

/** Repeat the previous value at a change date to draw goal changes as steps. */
export function balanceTargetPoints(
  days: BalanceDay[],
  programs: ProgramSummary[],
) {
  const points = days.map((day) => ({
    date: day.date,
    value: goalBalance(day, programs),
  }));
  return points.flatMap((point, index) => {
    const previous = points[index - 1];
    return previous &&
      previous.value !== null &&
      point.value !== null &&
      previous.value !== point.value
      ? [{ ...previous, date: point.date, marker: false }, point]
      : [point];
  });
}
