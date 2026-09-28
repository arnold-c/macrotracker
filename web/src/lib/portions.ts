export interface Portion { id: string; name: string; grams: number }

export const GRAMS_ID = '1g';

/** A weight is an amount, not a countable serving. Keep household measures. */
export function isMassOnly(name: string): boolean {
  return /^\s*(?:(?:\d+(?:[.,]\d+)?|\d+\s*\/\s*\d+)\s*)?(?:g|grams?|oz|ounces?)\b/i.test(name);
}

export function portionChoices(portions: Portion[]): Portion[] {
  const named = portions.filter((p) => p.id !== GRAMS_ID && p.id !== '100g' && !isMassOnly(p.name));
  const grams = portions.find((p) => p.id === GRAMS_ID);
  return grams ? [...named, grams] : named;
}

export function initialPortion(portions: Portion[], defaultId: string): { id: string; quantity: number } {
  const selected = portions.find((p) => p.id === defaultId);
  if (selected && !portionChoices(portions).some((p) => p.id === defaultId)) {
    return { id: GRAMS_ID, quantity: selected.grams };
  }
  return { id: defaultId, quantity: defaultId === GRAMS_ID ? 100 : 1 };
}

export function portionLabel(portion: Portion): string {
  if (portion.id === GRAMS_ID) return 'g';
  return /\b\d+(?:[.,]\d+)?\s*(?:g|oz)\b/i.test(portion.name)
    ? portion.name : `${portion.name} (${portion.grams} g)`;
}
