import { reportQuery } from '../api';
import { api, localDay, moveDay } from '../api';
import { weekOf, type WeekStart } from '../diary/diary-calendar';
import type { ProgramReport } from './progress-summary';

export interface CheckInTarget {
  week_start: string;
  calories: number;
  protein_g: number;
  fat_g: number;
  carbohydrate_g: number;
  source?: string;
}

export function checkInDue(
  today: string,
  weekStart: WeekStart,
  target: CheckInTarget | null,
): boolean {
  const week = weekOf(today, weekStart)[0];
  return target?.source !== 'weekly' || target.week_start !== week;
}

/** Both current-week flows explicitly use the phone's calculation date. */
export function confirmWeeklyTargets(
  week: string,
  asOf = localDay(new Date()),
): Promise<CheckInTarget> {
  return api<CheckInTarget>(
    `/check-ins/${encodeURIComponent(week)}${reportQuery({ as_of: asOf }, localDay(new Date()))}`,
    { method: 'POST' },
  );
}

/** Compare through yesterday within the same program; historical callers use the boundary. */
export function weeklyReview(
  report: ProgramReport | null,
  week: string,
  asOf = week,
) {
  const end = moveDay(asOf, -1);
  const previousEnd = moveDay(end, -7);
  const expenditureAt = (date: string) =>
    report?.expenditure.findLast((p) => p.date <= date && p.kcal !== null)
      ?.kcal ?? null;
  const weightAt = (date: string) =>
    report?.trend.findLast((p) => p.date <= date)?.kg ?? null;
  const comparison = (
    current: number | null,
    previous: number | null,
    precision: number,
  ) => {
    const change =
      current === null || previous === null ? null : current - previous;
    const rounded =
      change === null ? null : Math.round(change * precision) / precision;
    return {
      current,
      previous,
      change,
      direction:
        rounded === null
          ? 'Not enough history'
          : rounded > 0
            ? 'Up'
            : rounded < 0
              ? 'Down'
              : 'Flat',
    };
  };
  const startingPrior =
    report?.summary?.started_on === asOf
      ? (report.summary.goal?.prior_mean ?? null)
      : null;
  return {
    expenditure: comparison(
      expenditureAt(end) ?? startingPrior,
      expenditureAt(previousEnd),
      1,
    ),
    weight: comparison(weightAt(end), weightAt(previousEnd), 100),
  };
}
