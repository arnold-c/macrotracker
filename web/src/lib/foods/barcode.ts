export function preferredBarcodeMatch<T extends { source: string }>(
  matches: T[],
): T | undefined {
  return (
    matches.find((food) => food.source === 'custom') ??
    (matches.length === 1 ? matches[0] : undefined)
  );
}
