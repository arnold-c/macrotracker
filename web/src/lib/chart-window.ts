// Dates are UTC day numbers so window changes do not depend on local DST.
export function zoomWindow(start: number, end: number, scale: number, earliest: number, latest: number) {
  const span = Math.max(0, Math.min(latest - earliest, Math.max(1, Math.round((end - start) / scale))));
  const centre = (start + end) / 2;
  const from = Math.max(earliest, Math.min(latest - span, Math.round(centre - span / 2)));
  return { start: from, end: from + span };
}

export function shiftWindow(start: number, end: number, shift: number, earliest: number, latest: number) {
  const span = end - start;
  const from = Math.max(earliest, Math.min(latest - span, Math.round(start + shift)));
  return { start: from, end: from + span };
}
