import type { DiaryEntry, Nutrient } from '../api';
import type { Portion } from '../foods/portions';

/**
 * Nutrients for an unsaved amount edit, scaled from the logged entry by
 * weight. Invalid or unknown amounts keep the logged nutrients.
 */
export function previewNutrients(
  entry: Pick<DiaryEntry, 'grams' | 'nutrients'>,
  portions: Portion[],
  portionId: string,
  quantity: number,
): Nutrient[] {
  const portion = portions.find((p) => p.id === portionId);
  if (!portion || !(quantity > 0) || !(entry.grams > 0)) return entry.nutrients;
  const scale = (portion.grams * quantity) / entry.grams;
  return entry.nutrients.map((n) => ({ ...n, amount: n.amount * scale }));
}
