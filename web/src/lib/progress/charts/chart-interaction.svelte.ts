export type DateWindow = { start: number; end: number } | null;
export type ChartRange =
  '1W' | '2W' | '1M' | '3M' | '6M' | '1Y' | 'All time' | 'Custom';
export type ChartView = {
  range: ChartRange;
  selectedEnd: string;
  customWindow: DateWindow;
  offset: number;
};
export type ChartSession = { view: ChartView | null };

/** The caller chooses visit retention and defaults; the renderer gets one view. */
export function initialChartView(
  today: string,
  defaultRange: Exclude<ChartRange, 'Custom'>,
  saved?: ChartView | null,
): ChartView {
  return {
    range: saved?.range ?? defaultRange,
    selectedEnd: saved?.selectedEnd ?? today,
    customWindow: saved?.customWindow ?? null,
    offset: saved?.offset ?? 0,
  };
}
