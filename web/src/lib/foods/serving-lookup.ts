import {
  parseServingName,
  type MeasureInput,
  type NewPortion,
} from './custom-portions';
import type { Portion } from './portions';

export interface PortionReference extends MeasureInput {
  grams: number;
  url: string;
  quote: string;
  note: string;
}
export interface CopySelection {
  portionId: string;
  quantity: number;
}

function normalizedLabel(label: string): string {
  return label
    .replace(/\s*\([^)]*\)/g, '')
    .trim()
    .toLowerCase()
    .replace(/\.$/, '')
    .replace(/s$/, '');
}

/** Canonical units use the app's metric volumes, not an assumed food density. */
export function volumeUnit(label: string): string | null {
  const unit = normalizedLabel(label);
  if (['tsp', 'teaspoon'].includes(unit)) return 'tsp';
  if (['tbsp', 'tablespoon'].includes(unit)) return 'tbsp';
  if (unit === 'cup') return 'cup';
  if (['ml', 'millilitre', 'milliliter'].includes(unit)) return 'mL';
  return null;
}

/** The current household amount, including portions named with more than one unit. */
export function selectedMeasure(
  portions: Portion[],
  portionId: string,
  quantity: number,
): MeasureInput | undefined {
  const portion = portions.find((p) => p.id === portionId);
  if (!portion || ['1g', '1oz', '100g'].includes(portion.id)) return undefined;
  const measure = parseServingName(portion.name);
  return { quantity: measure.quantity * quantity, label: measure.label };
}

/** Match the whole unit; tbsp must never match tsp by a substring accident. */
export function describedSelection(
  portions: Portion[],
  measure: MeasureInput,
): CopySelection | null {
  const normalize = (label: string) =>
    volumeUnit(label) ?? normalizedLabel(label);
  const unit = normalize(measure.label);
  const massId = ['g', 'gram'].includes(unit)
    ? '1g'
    : ['oz', 'ounce'].includes(unit)
      ? '1oz'
      : null;
  if (massId && portions.some((p) => p.id === massId))
    return { portionId: massId, quantity: measure.quantity };
  for (const portion of portions) {
    const named = parseServingName(portion.name);
    if (named.quantity > 0 && normalize(named.label) === unit) {
      return {
        portionId: portion.id,
        quantity: measure.quantity / named.quantity,
      };
    }
  }
  return null;
}

const multiples: Record<string, [string, number]> = {
  kg: ['g', 1000],
  kilogram: ['g', 1000],
  l: ['mL', 1000],
  litre: ['mL', 1000],
  liter: ['mL', 1000],
  lb: ['oz', 16],
  pound: ['oz', 16],
};

/** Exact multiples of a base unit (kg, L, lb), never a food density. */
export function baseMeasure(measure: MeasureInput): MeasureInput {
  const multiple = multiples[normalizedLabel(measure.label)];
  return multiple
    ? { quantity: measure.quantity * multiple[1], label: multiple[0] }
    : measure;
}

/** A source's recorded amount when the food has that unit, otherwise grams. */
export function recordedSelection(
  portions: Portion[],
  measure: MeasureInput | null | undefined,
  grams: number,
): CopySelection {
  return (
    (measure && describedSelection(portions, baseMeasure(measure))) || {
      portionId: '1g',
      quantity: grams,
    }
  );
}

/** Do not copy virtual gram/ounce choices or contradictory old volume portions. */
export function copyPortions(
  added: NewPortion[],
  existing: Portion[],
): NewPortion[] {
  const names = new Set(added.map((p) => p.name.toLowerCase()));
  const hasVolume = added.some((p) =>
    volumeUnit(parseServingName(p.name).label),
  );
  return [
    ...added,
    ...existing
      .filter(
        (p) =>
          !['1g', '1oz', '100g'].includes(p.id) &&
          !names.has(p.name.toLowerCase()) &&
          !(hasVolume && volumeUnit(parseServingName(p.name).label)),
      )
      .map((p) => ({ name: p.name, grams: p.grams, is_label_serving: false })),
  ];
}
