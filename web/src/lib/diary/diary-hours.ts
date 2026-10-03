import { amount, type DiaryEntry } from '../api';
import { diaryNutrients } from './diary-totals';

export const hourOf = (entry: DiaryEntry) =>
  new Intl.DateTimeFormat('en-GB', {
    hour: '2-digit',
    hourCycle: 'h23',
    timeZone: entry.time_zone,
  }).format(new Date(entry.eaten_at));

export type HourGroup = {
  hour: string;
  items: DiaryEntry[];
  totals: number[];
  // Logged occupancy is stable while drag previews replace items with shadows.
  readonly empty: boolean;
};

export interface DiaryHourPreferences {
  diary_show_all_hours: boolean;
  diary_start_hour: number;
  diary_end_hour: number;
}

export const diaryHourLabel = (hour: number) =>
  hour === 0
    ? 'Midnight (12 AM)'
    : `${hour % 12 || 12} ${hour < 12 ? 'AM' : 'PM'}`;

/** Inclusive clock range; an end before the start wraps through midnight. */
export function diaryHours(
  entries: DiaryEntry[],
  showAll = false,
  startHour = 0,
  endHour = 23,
): HourGroup[] {
  const byHour: Record<string, DiaryEntry[]> = {};
  if (showAll)
    for (let hour = 0; hour < 24; hour++) {
      const inRange =
        startHour <= endHour
          ? hour >= startHour && hour <= endHour
          : hour >= startHour || hour <= endHour;
      if (inRange) byHour[String(hour).padStart(2, '0')] = [];
    }
  for (const entry of entries) (byHour[hourOf(entry)] ??= []).push(entry);
  return Object.entries(byHour)
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([hour, items]) => ({
      hour,
      items,
      empty: items.length === 0,
      totals: diaryNutrients.map((key) =>
        items.reduce(
          (sum, item) => sum + (amount(item.nutrients, key) ?? 0),
          0,
        ),
      ),
    }));
}
