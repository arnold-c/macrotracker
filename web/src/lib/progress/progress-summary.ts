import { api, moveDay } from '../api';
import { weekOf, type WeekStart } from '../diary/diary-calendar';
import type { ExpenditurePoint } from './report-series';
import type { ProgramSummary } from './programs';
import type { DatePeriod } from './charts/chart-ranges';

import type { TrendPoint as WeightPoint } from './weigh-ins';
export interface ProgramReport {
  summary: ProgramSummary;
  expenditure: ExpenditurePoint[];
  trend: WeightPoint[];
  weigh_ins: WeightPoint[];
}
/** One timeline read belongs to the page, shared by its charts and summary. */
export function loadProgramTimeline(date: string): Promise<ProgramSummary[]> {
  return api<ProgramSummary[]>(`/programs?date=${date}`);
}

/** Resolve the program containing the report date, never a later program. */
export async function currentProgramReport(
  date: string,
  timeline?: ProgramSummary[],
): Promise<ProgramReport | null> {
  const programs = timeline ?? await loadProgramTimeline(date);
  const current = programs.findLast(
    (program) =>
      program.started_on <= date &&
      (program.ended_on === null || program.ended_on >= date),
  );
  return current
    ? api<ProgramReport>(
        `/programs/${encodeURIComponent(current.id)}?date=${date}`,
      )
    : null;
}

const daysBetween = (start: string, end: string) =>
  (Date.parse(`${end}T00:00:00Z`) - Date.parse(`${start}T00:00:00Z`)) /
  86400000;

/** Only whole calendar weeks inside the program/report interval qualify. */
export function completedWeeks(
  start: string,
  end: string,
  weekStart: WeekStart,
): string[][] {
  const weeks: string[][] = [];
  let first = weekOf(start, weekStart)[0];
  if (first < start) first = moveDay(first, 7);
  while (moveDay(first, 6) <= end) {
    weeks.push(weekOf(first, weekStart));
    first = moveDay(first, 7);
  }
  return weeks;
}

/** Weight progress across the whole program, towards its target. */
export function weightProgress(report: ProgramReport, weekStart: WeekStart) {
  return weightChange(
    { scale: report.weigh_ins, trend: report.trend },
    { start: report.summary.started_on, end: report.summary.report_end },
    weekStart,
    report.summary.goal?.target_weight_kg ?? null,
  );
}

export type WeightChange = ReturnType<typeof weightChange>;

/** Scale/trend endpoints and weekly trend change within one period. */
export function weightChange(
  weights: { scale: WeightPoint[]; trend: WeightPoint[] },
  { start, end }: DatePeriod,
  weekStart: WeekStart,
  targetKg: number | null = null,
) {
  const inPeriod = (points: WeightPoint[]) =>
    points
      .filter((point) => point.date >= start && point.date <= end)
      .toSorted((a, b) => a.date.localeCompare(b.date));
  const scale = inPeriod(weights.scale);
  const trend = inPeriod(weights.trend);
  const endpoints = (points: WeightPoint[]) => {
    const first = points[0] ?? null;
    const current = points.at(-1) ?? null;
    return {
      first,
      current,
      change: first && current ? current.kg - first.kg : null,
      remaining: current && targetKg !== null ? targetKg - current.kg : null,
    };
  };
  const byDate = new Map(trend.map((point) => [point.date, point.kg]));
  const means = completedWeeks(start, end, weekStart).flatMap((week) => {
    const values = week.map((date) => byDate.get(date));
    return values.every((value) => value !== undefined)
      ? [
          {
            date: week[0],
            kg: (values as number[]).reduce((sum, kg) => sum + kg, 0) / 7,
          },
        ]
      : [];
  });
  const first = means[0];
  const last = means.at(-1);
  const weeklyChange =
    first && last && first !== last
      ? (last.kg - first.kg) / (daysBetween(first.date, last.date) / 7)
      : null;
  return { scale: endpoints(scale), trend: endpoints(trend), weeklyChange };
}

export function expenditureProgress(
  points: ExpenditurePoint[],
  start: string,
  end: string,
  weekStart: WeekStart,
) {
  const within = points.filter(
    (point) => point.date >= start && point.date <= end,
  );
  const latest = within.findLast((point) => point.kcal !== null) ?? null;
  const weeks = completedWeeks(start, end, weekStart).slice(-2);
  const byDate = new Map(within.map((point) => [point.date, point]));
  const means = weeks.map((week) => {
    const days = week.map((date) => byDate.get(date));
    // A prior or carried estimate is not a day of consistent estimation.
    return days.every((point) => point?.updated && point.kcal !== null)
      ? days.reduce((sum, point) => sum + point!.kcal!, 0) / 7
      : null;
  });
  const [previous, current] = means;
  const percent =
    previous != null && current != null && previous > 0
      ? (current / previous - 1) * 100
      : null;
  const status =
    percent === null
      ? 'Insufficient data'
      : percent > 3 + 1e-10
        ? 'Increasing'
        : percent < -3 - 1e-10
          ? 'Decreasing'
          : 'Flat';
  return {
    latest,
    percent,
    status,
    previous: previous ?? null,
    current: current ?? null,
    weeks: weeks.map((week) => week[0]),
  };
}
