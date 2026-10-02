// Use the intended meal's local clock time; callers without a meal use now.
export function foodTimeQuery(time?: string, now = new Date()): string {
  const clock =
    time ||
    `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
  return `time=${encodeURIComponent(clock)}`;
}
