import { SHADOW_ITEM_MARKER_PROPERTY_NAME, TRIGGERS } from 'svelte-dnd-action';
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
  // Logged occupancy stays stable; presentation also considers preview items.
  readonly empty: boolean;
  previewOutside?: boolean;
};

// An occupied hour remains expanded while its shadow is still inside, but
// collapses as soon as that preview leaves. Originally empty targets stay
// compact even while a shadow reserves insertion space.
export const isShadowEntry = (item: DiaryEntry) =>
  !!(item as DiaryEntry & { [SHADOW_ITEM_MARKER_PROPERTY_NAME]?: boolean })[
    SHADOW_ITEM_MARKER_PROPERTY_NAME
  ];

export const isEmptyHour = (group: HourGroup) =>
  group.empty ||
  !group.items.some((item) => !group.previewOutside || !isShadowEntry(item));

export function hourPreview(
  group: HourGroup,
  items: DiaryEntry[],
  trigger: string,
): HourGroup {
  // Keep the library's fallback shadow for outside-drop restoration, but do
  // not let it reserve origin space while the pointer is actually outside.
  return {
    ...group,
    items,
    previewOutside: [
      TRIGGERS.DRAGGED_ENTERED_ANOTHER,
      TRIGGERS.DRAGGED_LEFT,
      TRIGGERS.DRAGGED_LEFT_ALL,
    ].some((left) => left === trigger),
  };
}

export interface DiaryHourPreferences {
  diary_show_all_hours: boolean;
  diary_show_all_hours_mobile?: boolean;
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
