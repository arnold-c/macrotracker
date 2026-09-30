type Point = { date: string; value: number | null };
type Band = { date: string; lower: number | null; upper: number | null };
export interface TooltipSeries {
  label: string;
  color: string;
  points: Point[];
  band?: Band[];
  innerBand?: Band[];
  /** Series sharing a hover label (e.g. solid and dashed parts of one
   * estimate) are shown as a single row. Defaults to the legend label. */
  hoverLabel?: string;
  /** Leave the row out when there is no value, e.g. reference-only data. */
  optional?: boolean;
  /** Show an explicit + for positive values, e.g. a calorie surplus. */
  signed?: boolean;
}
export interface Interval { lower: number; upper: number }
export interface TooltipRow { label: string; color: string; value: number | null; inner: Interval | null; outer: Interval | null; signed: boolean }

const at = <T extends { date: string }>(points: T[] | undefined, date: string) => points?.findLast(p => p.date === date);
const interval = (band: Band | undefined): Interval | null =>
  band && band.lower !== null && band.upper !== null ? { lower: band.lower, upper: band.upper } : null;

/** One row per hover label with the value on `date`. The last point on a
 * date wins, so a step's inferred value is shown rather than its corner. */
export function tooltipRows(series: TooltipSeries[], date: string): TooltipRow[] {
  const rows = new Map<string, TooltipRow & { optional: boolean }>();
  for (const s of series) {
    const label = s.hoverLabel ?? s.label;
    const row = rows.get(label) ?? { label, color: s.color, value: null, inner: null, outer: null, signed: !!s.signed, optional: true };
    row.value ??= at(s.points, date)?.value ?? null;
    row.inner ??= interval(at(s.innerBand, date));
    row.outer ??= interval(at(s.band, date));
    row.optional &&= !!s.optional;
    rows.set(label, row);
  }
  return [...rows.values()].filter(row => row.value !== null || !row.optional)
    .map(({ optional: _, ...row }) => row);
}

/** kcal are whole numbers; body weight keeps one decimal. */
export function formatNumber(value: number, unit: string, signed = false) {
  const magnitude = Math.abs(value).toFixed(unit === 'kcal' ? 0 : 1);
  const zero = Number(magnitude) === 0;
  return `${value < 0 && !zero ? '−' : signed && !zero ? '+' : ''}${magnitude}`;
}

export const formatValue = (value: number, unit: string, signed = false) =>
  `${formatNumber(value, unit, signed)}${unit ? ` ${unit}` : ''}`;
