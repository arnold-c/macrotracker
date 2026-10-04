/** Keep zero labelled when visible without crowding it with a nearby tick. */
export function axisTicks(min: number, max: number, compact = false): number[] {
  const ticks = Array.from(
    { length: compact ? 4 : 5 },
    (_, step) => max - (step * (max - min)) / 4,
  );
  if (min <= 0 && max >= 0) {
    const nearest = ticks.reduce(
      (best, value, index) =>
        Math.abs(value) < Math.abs(ticks[best]) ? index : best,
      0,
    );
    ticks[nearest] = 0;
  }
  return ticks;
}
