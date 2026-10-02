/** Keep a row at its prior viewport position unless the sticky actions cover it. */
export function selectionScrollDelta(
  previousTop: number,
  currentTop: number,
  panelBottom: number,
): number {
  return currentTop - Math.max(previousTop, panelBottom + 8);
}
