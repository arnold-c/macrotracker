/** Keys that move the palette's highlighted command, wrapping at both ends. */
const steps: Record<string, number> = { ArrowDown: 1, ArrowUp: -1 };

export function moveSelection(key: string, active: number, count: number): number | null {
  const step = steps[key];
  if (!step || !count) return null;
  return (active + step + count) % count;
}
