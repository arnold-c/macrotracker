import {
  chartRanges,
  rangeDays,
  type PresetRange,
} from './charts/chart-ranges';

const key = 'progress-overview-range-v1';
/** The overview's original fixed period. */
export const defaultOverviewRange: PresetRange = '3M';

export const overviewRangeLabels: Record<PresetRange, string> = {
  '1W': 'last week',
  '2W': 'last 2 weeks',
  '1M': 'last month',
  '3M': 'last 3 months',
  '6M': 'last 6 months',
  '1Y': 'last year',
  'All time': 'all time',
};

const isRange = (value: unknown): value is PresetRange =>
  (chartRanges as readonly unknown[]).includes(value);

/** The period last chosen on this device, remembered across sessions. */
export function readOverviewRange(): PresetRange {
  try {
    const saved = localStorage.getItem(key);
    return isRange(saved) ? saved : defaultOverviewRange;
  } catch {
    return defaultOverviewRange;
  }
}

export function saveOverviewRange(range: PresetRange): void {
  try {
    localStorage.setItem(key, range);
  } catch {
    /* storage unavailable: the choice lasts for this visit only */
  }
}

/** Points dated within `range` days ending on `today`; all time keeps all. */
export function inOverviewRange<T extends { date: string }>(
  points: T[],
  range: PresetRange,
  today: string,
): T[] {
  if (range === 'All time') return points;
  const dayMs = 86400000;
  const first = new Date(
    Date.parse(`${today}T00:00:00Z`) - (rangeDays[range] - 1) * dayMs,
  )
    .toISOString()
    .slice(0, 10);
  return points.filter((point) => point.date >= first);
}
