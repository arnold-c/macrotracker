export function sparklineSegments(
  values: (number | null)[],
  width = 300,
  height = 90,
): string[] {
  const known = values.filter(
    (value): value is number => value !== null && Number.isFinite(value),
  );
  if (!known.length) return [];
  const min = Math.min(...known);
  const max = Math.max(...known);
  const span = max - min;
  const segments: string[] = [];
  let segment: string[] = [];
  values.forEach((value, index) => {
    if (value === null || !Number.isFinite(value)) {
      if (segment.length) segments.push(segment.join(' '));
      segment = [];
    } else {
      const x =
        values.length === 1 ? width / 2 : (index * width) / (values.length - 1);
      const y =
        span === 0
          ? height / 2
          : height - 8 - ((value - min) * (height - 16)) / span;
      segment.push(`${x},${y}`);
    }
  });
  if (segment.length) segments.push(segment.join(' '));
  return segments;
}
