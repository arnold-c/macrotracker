export interface WeightPoint {
  date: string;
  value: number;
}

/** Style each daily segment by whether its endpoint has weigh-ins on at
 * least 10 distinct calendar days in the preceding 14 days. Both series
 * share transition endpoints so a change of style never breaks the line. */
export function weightTrendLines(
  points: WeightPoint[],
  weighInDates: string[],
) {
  const measured = [...new Set(weighInDates)].map((date) =>
    Date.parse(`${date}T00:00:00Z`),
  );
  const solid: { date: string; value: number | null }[] = [];
  const sparse: { date: string; value: number | null }[] = [];
  for (let index = 0; index < points.length; index++) {
    const point = points[index];
    const end = Date.parse(`${point.date}T00:00:00Z`);
    const enough =
      measured.filter((date) => date <= end && date > end - 14 * 86400000)
        .length >= 10;
    const selected = enough ? solid : sparse;
    const other = enough ? sparse : solid;
    if (index > 0 && selected[index - 1]?.value === null) {
      selected[index - 1] = points[index - 1];
    }
    selected.push(point);
    other.push({ date: point.date, value: null });
  }
  return { solid, sparse };
}
