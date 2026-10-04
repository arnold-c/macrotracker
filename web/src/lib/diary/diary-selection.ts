// IDs must follow the displayed timeline order, including across hour groups.
export function diarySelectionRange(
  ids: string[],
  anchor: string | null,
  target: string,
): string[] {
  const start = anchor === null ? -1 : ids.indexOf(anchor);
  const end = ids.indexOf(target);
  if (start < 0 || end < 0) return [target];
  return ids.slice(Math.min(start, end), Math.max(start, end) + 1);
}

/** Keep a row at its prior viewport position unless the sticky actions cover it. */
export function selectionScrollDelta(
  previousTop: number,
  currentTop: number,
  panelBottom: number,
): number {
  return currentTop - Math.max(previousTop, panelBottom + 8);
}
