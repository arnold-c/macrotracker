export interface Portion {
  id: string;
  name: string;
  grams: number;
  /** Present on food-detail wire responses; synthetic measures may omit it. */
  is_label_serving?: boolean;
}

export const GRAMS_ID = '1g';
export const OUNCES_ID = '1oz';
export const GRAMS_PER_OUNCE = 28.349_523_125;

/** A weight is an amount, not a countable serving. Keep household measures. */
export function isMassOnly(name: string): boolean {
  return /^\s*(?:(?:\d+(?:[.,]\d+)?|\d+\s*\/\s*\d+)\s*)?(?:g|grams?|oz|ounces?)\b/i.test(
    name,
  );
}

export function isVolumeOnly(name: string): boolean {
  return /^\s*\d+(?:[.,]\d+)?\s*ml\s*(?:\([^)]*\))?\s*$/i.test(name);
}

export function millilitrePortion(portions: Portion[]): Portion | undefined {
  return portions.find((p) => /^\s*1(?:\.0+)?\s*ml\s*$/i.test(p.name));
}

export function portionChoices(portions: Portion[]): Portion[] {
  const ml = millilitrePortion(portions);
  const named = portions.filter(
    (p) =>
      ![GRAMS_ID, OUNCES_ID, '100g'].includes(p.id) &&
      !isMassOnly(p.name) &&
      (!ml || !isVolumeOnly(p.name)),
  );
  return [
    ...named,
    ...(ml ? [ml] : []),
    ...[GRAMS_ID, OUNCES_ID].flatMap((id) =>
      portions.filter((p) => p.id === id),
    ),
  ];
}

export function initialPortion(
  portions: Portion[],
  defaultId: string,
  defaultQuantity = defaultId === GRAMS_ID ? 100 : 1,
): { id: string; quantity: number } {
  const selected = portions.find((p) => p.id === defaultId);
  if (selected && !portionChoices(portions).some((p) => p.id === defaultId)) {
    const ml = isVolumeOnly(selected.name)
      ? millilitrePortion(portions)
      : undefined;
    return ml
      ? { id: ml.id, quantity: (defaultQuantity * selected.grams) / ml.grams }
      : { id: GRAMS_ID, quantity: defaultQuantity * selected.grams };
  }
  return { id: defaultId, quantity: defaultQuantity };
}

/** "150 g", "2 mL" or "1.5 × 1 cup"; unit portions read as amounts. */
export function amountLabel(portion: Portion | undefined, quantity: number): string {
  const amount = Number(quantity.toFixed(2));
  if (!portion) return `${amount} × Choose a serving`;
  const label = portionLabel(portion);
  return ['g', 'oz', 'mL'].includes(label)
    ? `${amount} ${label}`
    : `${amount} × ${portion.name}`;
}

export function portionLabel(portion: Portion): string {
  if (portion.id === GRAMS_ID) return 'g';
  if (portion.id === OUNCES_ID) return 'oz';
  if (/^\s*1(?:\.0+)?\s*ml\s*$/i.test(portion.name)) return 'mL';
  return /\b\d+(?:[.,]\d+)?\s*(?:g|oz)\b/i.test(portion.name)
    ? portion.name
    : `${portion.name} (${portion.grams} g)`;
}
