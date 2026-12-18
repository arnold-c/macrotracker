/** Two-click date-range selection in a single calendar. Dates are YYYY-MM-DD,
 * so string order is date order. */

export type DayRole = 'start' | 'end' | 'between' | null;

/** First click anchors a start; a second, different day completes the
 * period in either order. Clicking the anchor again cancels it. */
export function pickDay(
  anchor: string | null,
  day: string,
): { anchor: string | null; period?: { start: string; end: string } } {
  if (anchor === null) return { anchor: day };
  if (day === anchor) return { anchor: null };
  return {
    anchor: null,
    period:
      day < anchor ? { start: day, end: anchor } : { start: anchor, end: day },
  };
}

/** How a day is highlighted: the chosen period, or while picking, the
 * anchor to the hovered day. */
export function dayRole(day: string, from: string, to: string): DayRole {
  const [start, end] = from <= to ? [from, to] : [to, from];
  if (day === start) return 'start';
  if (day === end) return 'end';
  return day > start && day < end ? 'between' : null;
}

/** First day of the month before or after `month` (a YYYY-MM-01 date). */
export function shiftMonth(month: string, offset: number): string {
  const year = Number(month.slice(0, 4));
  const index = Number(month.slice(5, 7)) - 1 + offset;
  const shifted = new Date(Date.UTC(year, index, 1));
  return shifted.toISOString().slice(0, 10);
}
