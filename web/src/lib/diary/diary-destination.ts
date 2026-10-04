import type { DiaryEntry } from '../api';
import { diaryTime } from './diary-queue';

/** Wall-clock time as displayed in the source diary, not the browser's zone. */
export function entryTime(entry: DiaryEntry): string {
  return new Intl.DateTimeFormat('en-GB', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hourCycle: 'h23',
    timeZone: entry.time_zone,
  }).format(new Date(entry.eaten_at));
}

/** A blank time preserves each source's own time on the destination date. */
export function destinationTimes(
  entries: DiaryEntry[],
  date: string,
  time: string,
) {
  return entries.map((entry) => {
    const original = entryTime(entry);
    const when = diaryTime(date, time || original.slice(0, 5));
    if (!time) {
      const eaten = new Date(when.eaten_at);
      eaten.setSeconds(
        Number(original.slice(6, 8)),
        new Date(entry.eaten_at).getMilliseconds(),
      );
      when.eaten_at = eaten.toISOString();
    }
    return when;
  });
}
