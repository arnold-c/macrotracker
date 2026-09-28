// Label amounts use their displayed units, per serving; the API stores
// those same units per 100 g. Empty fields remain unknown, never zero.
export function labelToPer100(values: Record<string, string>, grams: number): Record<string, number> {
  if (!Number.isFinite(grams) || grams <= 0) throw new Error('Enter a positive serving weight in grams.');
  return Object.fromEntries(Object.entries(values).filter(([, raw]) => raw.trim() !== '').map(([key, raw]) => {
    const amount = Number(raw);
    if (!Number.isFinite(amount) || amount < 0) throw new Error(`Invalid amount for ${key}`);
    return [key, amount * 100 / grams];
  }));
}
