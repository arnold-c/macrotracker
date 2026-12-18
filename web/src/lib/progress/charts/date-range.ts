/** Date-range selection in a single calendar. Dates are YYYY-MM-DD, so
 * string order is date order. */

export type Period = { start: string; end: string };
export type DayRole = 'start' | 'end' | 'between' | null;

/** `idle`: showing the period; `anchor`: a new range's first day is chosen;
 * `move`: one end of the period is picked up and follows the next day. */
export type Selection =
  | { mode: 'idle' }
  | { mode: 'anchor'; day: string }
  | { mode: 'move'; edge: 'start' | 'end' };

export const idle: Selection = { mode: 'idle' };

const ordered = (a: string, b: string): Period =>
  a <= b ? { start: a, end: b } : { start: b, end: a };

/** One tap (or the release of a drag) on `day`. Returns the next selection
 * and, when a change is complete, the new period. A period is always at
 * least two days. */
export function tapDay(
  selection: Selection,
  day: string,
  period: Period,
): { selection: Selection; period?: Period } {
  if (selection.mode === 'idle') {
    if (day === period.start)
      return { selection: { mode: 'move', edge: 'start' } };
    if (day === period.end) return { selection: { mode: 'move', edge: 'end' } };
    return { selection: { mode: 'anchor', day } };
  }
  if (selection.mode === 'anchor') {
    if (day === selection.day) return { selection: idle };
    return { selection: idle, period: ordered(selection.day, day) };
  }
  const moving = period[selection.edge];
  const fixed = selection.edge === 'start' ? period.end : period.start;
  if (day === moving) return { selection: idle };
  if (day === fixed) return { selection };
  return { selection: idle, period: ordered(fixed, day) };
}

/** The period to highlight: the chosen one, or a preview towards `hover`
 * (the pointer, or the finger while dragging). */
export function previewPeriod(
  selection: Selection,
  period: Period,
  hover: string | null,
): Period {
  if (selection.mode === 'anchor')
    return ordered(selection.day, hover ?? selection.day);
  if (selection.mode === 'move' && hover) {
    const fixed = selection.edge === 'start' ? period.end : period.start;
    return hover === fixed ? period : ordered(fixed, hover);
  }
  return period;
}

/** How a day is highlighted within a period. */
export function dayRole(day: string, period: Period): DayRole {
  if (day === period.start) return 'start';
  if (day === period.end) return 'end';
  return day > period.start && day < period.end ? 'between' : null;
}

/** First day of the month before or after `month` (a YYYY-MM-01 date). */
export function shiftMonth(month: string, offset: number): string {
  const year = Number(month.slice(0, 4));
  const index = Number(month.slice(5, 7)) - 1 + offset;
  const shifted = new Date(Date.UTC(year, index, 1));
  return shifted.toISOString().slice(0, 10);
}
