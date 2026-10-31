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

export type CheckInDecision = 'accepted' | 'rejected';
export type Macros = Pick<
  CheckInTarget,
  'calories' | 'protein_g' | 'fat_g' | 'carbohydrate_g'
>;
/** A suggestion and the targets in effect before its week, which rejecting keeps. */
export interface CheckInPreview {
  suggested: CheckInTarget;
  previous: CheckInTarget | null;
}
export interface CheckInHistoryEntry {
  goal_id: string;
  week_start: string;
  decided_on: string;
  decision: CheckInDecision;
  suggested: Macros;
  previous: Macros | null;
}

/** Current-week flows explicitly use the phone's calculation date. */
const checkInPath = (week: string, values: Record<string, string>) =>
  `/check-ins/${encodeURIComponent(week)}${reportQuery(values, localDay(new Date()))}`;

/** Calculate the week's suggestion without saving it. */
export function previewWeeklyTargets(
  week: string,
  asOf = localDay(new Date()),
): Promise<CheckInPreview> {
  return api<CheckInPreview>(checkInPath(week, { as_of: asOf }));
}

/** Accept the suggestion, or reject it to keep the earlier targets. */
export function decideWeeklyTargets(
  week: string,
  decision: CheckInDecision,
  asOf = localDay(new Date()),
): Promise<CheckInTarget> {
  return api<CheckInTarget>(checkInPath(week, { as_of: asOf, decision }), {
    method: 'POST',
  });
}

export function checkInHistory(): Promise<CheckInHistoryEntry[]> {
  return api<CheckInHistoryEntry[]>('/check-ins');
}

export interface MacroChange {
  label: string;
  unit: 'kcal' | 'g';
  from: number;
  to: number;
  /** Difference of the displayed (rounded) amounts. */
  change: number;
}

const macroFields = [
  ['Calories', 'calories', 'kcal'],
  ['Protein', 'protein_g', 'g'],
  ['Carbs', 'carbohydrate_g', 'g'],
  ['Fat', 'fat_g', 'g'],
] as const;

/** How `suggested` differs from `previous`, per displayed amount. */
export function macroChanges(suggested: Macros, previous: Macros): MacroChange[] {
  return macroFields.map(([label, key, unit]) => {
    const from = Math.round(previous[key]);
    const to = Math.round(suggested[key]);
    return { label, unit, from, to, change: to - from };
  });
}

/** e.g. "Calories +120 kcal (1950 to 2070)" or "Fat unchanged (64 g)". */
export function describeChange({ label, unit, from, to, change }: MacroChange) {
  if (!change) return `${label} unchanged (${to} ${unit})`;
  const sign = change > 0 ? '+' : '\u2212';
  return `${label} ${sign}${Math.abs(change)} ${unit} (${from} to ${to})`;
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
