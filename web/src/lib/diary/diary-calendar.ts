import { moveDay } from '../api';
export type WeekStart = 'monday' | 'sunday';
/** Rolling seven-day diary preview; the active local date is always fourth. */
export function centeredWeek(date: string): string[] {
  return Array.from({ length: 7 }, (_, index) => moveDay(date, index - 3));
}
export function weekOf(date: string, start: WeekStart): string[] {
  const weekday = new Date(`${date}T12:00:00`).getDay();
  const offset = (weekday - (start === 'sunday' ? 0 : 1) + 7) % 7;
  return Array.from({ length: 7 }, (_, index) => moveDay(date, index - offset));
}
export function monthOf(date: string, start: WeekStart): (string | null)[] {
  const first = `${date.slice(0, 7)}-01`;
  const last = new Date(
    Number(date.slice(0, 4)),
    Number(date.slice(5, 7)),
    0,
  ).getDate();
  const padding = weekOf(first, start).indexOf(first);
  return [
    ...Array<null>(padding).fill(null),
    ...Array.from({ length: last }, (_, index) => moveDay(first, index)),
  ];
}
