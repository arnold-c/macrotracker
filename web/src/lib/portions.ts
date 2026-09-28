export interface Portion { id: string; name: string; grams: number }

export const GRAMS_ID = '1g';
export const OUNCES_ID = '1oz';
export const GRAMS_PER_OUNCE = 28.349_523_125;

/** A weight is an amount, not a countable serving. Keep household measures. */
export function isMassOnly(name: string): boolean {
  return /^\s*(?:(?:\d+(?:[.,]\d+)?|\d+\s*\/\s*\d+)\s*)?(?:g|grams?|oz|ounces?)\b/i.test(name);
}

export function portionChoices(portions: Portion[]): Portion[] {
  const named = portions.filter((p) => ![GRAMS_ID, OUNCES_ID, '100g'].includes(p.id) && !isMassOnly(p.name));
  return [...named, ...[GRAMS_ID, OUNCES_ID].flatMap((id) => portions.filter((p) => p.id === id))];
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
  if (portion.id === OUNCES_ID) return 'oz';
  return /\b\d+(?:[.,]\d+)?\s*(?:g|oz)\b/i.test(portion.name)
    ? portion.name : `${portion.name} (${portion.grams} g)`;
}
