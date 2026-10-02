export const progressChartViewKey = Symbol('progress-chart-view');
export type ChartRange =
  '1W' | '2W' | '1M' | '3M' | '6M' | '1Y' | 'All time' | 'Custom';
export type ChartView = {
  range: ChartRange;
  selectedEnd: string;
  customWindow: { start: number; end: number } | null;
  offset: number;
};
export type ProgressChartSession = { view: ChartView | null };

export function isProgressReport(path: string): boolean {
  return [
    '/progress',
    '/weight',
    '/expenditure',
    '/balance',
    '/macros',
  ].includes(path.replace(/\/$/, ''));
}

/** A new visit starts fresh; navigation between reports preserves the view. */
export function enterProgressReports(
  session: ProgressChartSession,
  from: string,
  to: string,
): void {
  if (!isProgressReport(from) && isProgressReport(to)) session.view = null;
}
