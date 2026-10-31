type Point = { date: string; value: number | null };
export interface EstimateSeries {
  label: string;
  color: string;
  points: Point[];
  hoverLabel?: string;
  /** The series is (part of) a median estimate, e.g. trend weight. */
  estimate?: boolean;
}
export interface PeriodChange {
  label: string;
  color: string;
  from: { date: string; value: number };
  to: { date: string; value: number };
  change: number;
}

/** Change in each median estimate between its first and last values in
 * `start`–`end`. Series sharing a hover label (e.g. solid and dashed
 * parts) form one estimate. As in tooltips, the first such series with a
 * value on a date wins, and within it the last point (not a step corner). */
export function periodChanges(
  series: EstimateSeries[],
  start: string,
  end: string,
): PeriodChange[] {
  const groups = new Map<string, { color: string; byDate: Map<string, number> }>();
  for (const s of series.filter((s) => s.estimate)) {
    const label = s.hoverLabel ?? s.label;
    const group = groups.get(label) ?? { color: s.color, byDate: new Map() };
    const own = new Map<string, number>();
    for (const p of s.points)
      if (p.value !== null && p.date >= start && p.date <= end)
        own.set(p.date, p.value);
    for (const [date, value] of own)
      if (!group.byDate.has(date)) group.byDate.set(date, value);
    groups.set(label, group);
  }
  return [...groups].flatMap(([label, { color, byDate }]) => {
    const dates = [...byDate.keys()].sort();
    if (dates.length < 2) return [];
    const at = (date: string) => ({ date, value: byDate.get(date)! });
    const from = at(dates[0]);
    const to = at(dates.at(-1)!);
    return [{ label, color, from, to, change: to.value - from.value }];
  });
}
