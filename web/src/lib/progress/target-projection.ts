import { moveDay } from '../api';
import type { ProgramReport } from './progress-summary';

const dayNumber = (date: string) => Date.parse(`${date}T00:00:00Z`) / 86400000;

/** Recent observed trajectory, deliberately independent of the configured goal rate. */
export function targetProjection(report: ProgramReport): {
  date: string | null;
  reason: string;
} {
  const unavailable = (reason: string) => ({ date: null, reason });
  const { goal, started_on: start, report_end: end } = report.summary;
  const target = goal?.target_weight_kg;
  if (target == null)
    return unavailable('Set a target weight to see a projection.');
  const trend = report.trend
    .filter((p) => p.date >= start && p.date <= end && Number.isFinite(p.kg))
    .toSorted((a, b) => a.date.localeCompare(b.date));
  const latest = trend.at(-1);
  if (!latest || latest.date < moveDay(end, -7))
    return unavailable('Insufficient recent trend data.');
  const remaining = target - latest.kg;
  const initialRemaining = target - trend[0].kg;
  if (
    remaining === 0 ||
    (initialRemaining !== 0 &&
      Math.sign(remaining) !== Math.sign(initialRemaining))
  ) {
    return unavailable('Target reached in the weight trend.');
  }
  const recent = trend.filter((p) => p.date >= moveDay(latest.date, -13));
  if (
    recent.length < 8 ||
    dayNumber(latest.date) - dayNumber(recent[0].date) < 7
  ) {
    return unavailable('Insufficient recent trend data.');
  }
  const origin = dayNumber(recent[0].date);
  const meanDay =
    recent.reduce((sum, p) => sum + dayNumber(p.date) - origin, 0) /
    recent.length;
  const meanKg = recent.reduce((sum, p) => sum + p.kg, 0) / recent.length;
  const variance = recent.reduce(
    (sum, p) => sum + (dayNumber(p.date) - origin - meanDay) ** 2,
    0,
  );
  const slope =
    recent.reduce(
      (sum, p) =>
        sum + (dayNumber(p.date) - origin - meanDay) * (p.kg - meanKg),
      0,
    ) / variance;
  if (Math.abs(slope) < 0.001)
    return unavailable('Trend is flat; no target date can be projected.');
  if (Math.sign(slope) !== Math.sign(remaining))
    return unavailable('Trend is moving away from the target.');
  const days = Math.ceil(remaining / slope - 1e-9);
  if (!Number.isFinite(days) || days > 36525)
    return unavailable('Target is too far away for a useful projection.');
  const date = moveDay(latest.date, days);
  if (date < end)
    return unavailable(
      'Insufficient recent trend data; refresh your weigh-ins.',
    );
  return { date, reason: '' };
}
