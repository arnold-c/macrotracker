// Use the intended meal's local clock time; callers without a meal use now.
export function foodClock(time?: string, now = new Date()): string {
  return time ||
    `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
}
export function foodTimeQuery(time?: string, now = new Date()): string {
  return `time=${encodeURIComponent(foodClock(time, now))}`;
}
