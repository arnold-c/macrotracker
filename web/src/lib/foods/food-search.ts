export interface Food {
  id: string;
  name: string;
  brand: string | null;
  source: string;
}
export interface Results {
  custom: Food[];
  common: Food[];
  branded: Food[];
}

export function preferredBarcodeMatch<T extends { source: string }>(
  matches: T[],
): T | undefined {
  return (
    matches.find((food) => food.source === 'custom') ??
    (matches.length === 1 ? matches[0] : undefined)
  );
}
