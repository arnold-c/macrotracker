/** Preset chart periods, in keyboard shortcut order (1–7). */
export const chartRanges = ['1W', '2W', '1M', '3M', '6M', '1Y', 'All time'] as const;
export type PresetRange = (typeof chartRanges)[number];

/** Inclusive local-date period, e.g. the dates a chart currently displays. */
export type DatePeriod = { start: string; end: string };

/** Days covered by each finite preset. */
export const rangeDays: Record<Exclude<PresetRange, 'All time'>, number> = {
  '1W': 7,
  '2W': 14,
  '1M': 30,
  '3M': 90,
  '6M': 180,
  '1Y': 365,
};
