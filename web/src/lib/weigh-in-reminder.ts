import { localDay } from './api';

/** A historical diary date must not change today's reminder. */
export function needsWeighIn(
  measurements: { local_date: string }[],
  now = new Date(),
): boolean {
  return !measurements.some(
    (measurement) => measurement.local_date === localDay(now),
  );
}
