export interface MeasureInput {
  quantity: number;
  label: string;
  weight: number;
  weightUnit: 'g' | 'oz';
  /** Known total volume of this measured portion, not a density guess. */
  volumeMl?: number;
}

export interface NewPortion { name: string; grams: number; is_label_serving: boolean }

export const GRAMS_PER_OUNCE = 28.349_523_125;
export const METRIC_VOLUMES_ML = [
  { label: 'mL', ml: 1 }, { label: 'tsp', ml: 5 },
  { label: 'tbsp', ml: 15 }, { label: 'cup', ml: 250 }
] as const;

export function portionName(quantity: number, label: string): string {
  return `${quantity} ${label.trim()}`;
}

/** Only supplied mass/volume pairs establish density. Never assume mL = g. */
export function buildPortions(measures: MeasureInput[]): NewPortion[] {
  if (!measures.length) throw new Error('Enter a label serving.');
  const portions: NewPortion[] = [];
  let density: number | undefined;
  for (const [index, measure] of measures.entries()) {
    const { quantity, label, weight, weightUnit, volumeMl } = measure;
    if (!Number.isFinite(quantity) || quantity <= 0 || !label.trim()
      || !Number.isFinite(weight) || weight <= 0 || !['g', 'oz'].includes(weightUnit)
      || (volumeMl !== undefined && (!Number.isFinite(volumeMl) || volumeMl <= 0))) {
      throw new Error('Each serving needs a positive quantity, label and measured weight.');
    }
    const grams = weightUnit === 'oz' ? weight * GRAMS_PER_OUNCE : weight;
    if (!Number.isFinite(grams)) throw new Error('Invalid serving weight.');
    const name = portionName(quantity, label);
    if (portions.some((p) => p.name.toLowerCase() === name.toLowerCase())) {
      throw new Error(`Duplicate serving: ${name}`);
    }
    portions.push({ name, grams, is_label_serving: index === 0 });
    const standardVolume = METRIC_VOLUMES_ML.find((unit) => unit.label.toLowerCase() === label.trim().toLowerCase());
    const volume = volumeMl ?? (standardVolume ? standardVolume.ml * quantity : undefined);
    if (volume !== undefined && density === undefined) {
      density = grams / volume;
      if (!Number.isFinite(density) || density <= 0) throw new Error('Invalid volume-to-weight equivalence.');
    }
  }
  if (density !== undefined) {
    for (const { label, ml } of METRIC_VOLUMES_ML) {
      const name = portionName(1, label);
      if (!portions.some((p) => p.name.toLowerCase() === name.toLowerCase())) {
        const grams = density * ml;
        if (!Number.isFinite(grams) || grams <= 0) throw new Error('Invalid derived weight.');
        portions.push({ name, grams, is_label_serving: false });
      }
    }
  }
  return portions;
}

export function parseServingName(name: string): { quantity: number; label: string } {
  const clean = name.replace(/\s*\([^)]*\b(?:g|oz)\b[^)]*\)/gi, '').trim();
  const match = /^(\d+(?:\.\d+)?|\d+\s*\/\s*\d+)\s+(.+)$/i.exec(clean);
  if (!match) return { quantity: 1, label: clean };
  const [top, bottom] = match[1].split('/').map(Number);
  return { quantity: bottom ? top / bottom : top, label: match[2] };
}
