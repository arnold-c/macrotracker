// Dates are UTC day numbers so window changes do not depend on local DST.
// Normalize pixel, line, and page wheel deltas to a consistent zoom speed.
export function wheelZoomScale(deltaY: number, deltaMode: number) {
  const speed = deltaMode === 1 ? 0.07 : deltaMode === 2 ? 0.8 : 0.002;
  return Math.exp(-deltaY * speed);
}

export function zoomWindow(
  start: number,
  end: number,
  scale: number,
  earliest: number,
  latest: number,
  anchor = 0.5,
) {
  const span = Math.max(
    0,
    Math.min(latest - earliest, Math.max(1, Math.round((end - start) / scale))),
  );
  const position = Math.max(0, Math.min(1, anchor));
  const from = Math.max(
    earliest,
    Math.min(
      latest - span,
      Math.round(start + (end - start - span) * position),
    ),
  );
  return { start: from, end: from + span };
}

export function resizeWindow(
  start: number,
  end: number,
  days: number,
  earliest: number,
  latest: number,
) {
  const span = Math.max(0, Math.min(latest - earliest, days - 1));
  const from = Math.max(
    earliest,
    Math.min(latest - span, Math.round((start + end - span) / 2)),
  );
  return { start: from, end: from + span };
}

export function shiftWindow(
  start: number,
  end: number,
  shift: number,
  earliest: number,
  latest: number,
) {
  const span = end - start;
  const from = Math.max(
    earliest,
    Math.min(latest - span, Math.round(start + shift)),
  );
  return { start: from, end: from + span };
}
