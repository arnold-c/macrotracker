import type { DiaryEntry } from '../api';

export interface ShareItem {
  id: string;
  name: string;
}
export interface Recipient {
  id: string;
  username: string;
}
export interface Delivery {
  recipient: Recipient;
  copied: ShareItem[];
  skipped: ShareItem[];
}

/** Several diary entries for one definition deliver only one Library copy. */
export function diaryShareItems(
  entries: DiaryEntry[],
  selected: string[],
): ShareItem[] {
  const unique = new Map<string, ShareItem>();
  for (const entry of entries) {
    if (selected.includes(entry.id) && entry.can_share) {
      unique.set(entry.food_id, { id: entry.food_id, name: entry.food_name });
    }
  }
  return [...unique.values()];
}

export function libraryShareItems(
  foods: (ShareItem & { source: string })[],
  selected: string[],
): ShareItem[] {
  return foods
    .filter(
      (food) =>
        selected.includes(food.id) &&
        ['custom', 'recipe'].includes(food.source),
    )
    .map(({ id, name }) => ({ id, name }));
}
