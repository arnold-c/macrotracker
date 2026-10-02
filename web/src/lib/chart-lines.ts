type Dated = { date: string };

/** Points inside [start, end] plus the nearest point beyond each edge, so
 * lines and bands run to the plot edge instead of stopping at the last
 * in-window point. Callers clip the overflow to the plot area. */
export function withNeighbours<T extends Dated>(
  points: T[],
  start: string,
  end: string,
): T[] {
  const sorted = points.toSorted((a, b) => a.date.localeCompare(b.date));
  const first = sorted.findIndex((p) => p.date >= start);
  const after = sorted.findIndex((p) => p.date > end);
  const from = first === -1 ? sorted.length - 1 : Math.max(0, first - 1);
  const through = after === -1 ? sorted.length - 1 : after;
  return sorted.slice(Math.max(0, from), through + 1);
}

/** Split points at null values into runs of consecutive defined values. A
 * single-point run cannot be drawn as a line and is shown as a marker. */
export function pointRuns<T extends { value: number | null }>(points: T[]) {
  const runs: (T & { value: number })[][] = [];
  let current: (T & { value: number })[] = [];
  for (const point of points) {
    if (point.value === null) {
      if (current.length) runs.push(current);
      current = [];
    } else current.push(point as T & { value: number });
  }
  if (current.length) runs.push(current);
  return {
    lines: runs.filter((run) => run.length > 1),
    isolated: runs.flatMap((run) => (run.length === 1 ? run : [])),
  };
}
