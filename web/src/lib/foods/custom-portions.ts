export interface MeasureInput {
  quantity: number;
  label: string;
}

export interface NewPortion {
  name: string;
  grams: number;
  is_label_serving: boolean;
}

export const GRAMS_PER_OUNCE = 28.349_523_125;
export const METRIC_VOLUMES_ML = [
  { label: 'mL', ml: 1 },
  { label: 'tsp', ml: 5 },
  { label: 'tbsp', ml: 15 },
  { label: 'cup', ml: 250 },
] as const;

export function portionName(quantity: number, label: string): string {
  return `${quantity} ${label.trim()}`;
}

/** Singularise common count labels without changing already singular words. */
function singleItemLabel(label: string): string {
  return label
    .trim()
    .replace(/\b(people|children|feet|teeth)\b$/i, (word) => {
      const singular: Record<string, string> = {
        people: 'person',
        children: 'child',
        feet: 'foot',
        teeth: 'tooth',
      };
      return singular[word.toLowerCase()];
    })
    .replace(/\b([^\s]+)s\b$/i, (plural, stem: string) => {
      if (/(?:ss|us|is|series|species)$/i.test(plural)) return plural;
      if (/(?:ches|shes|xes|zzes|sses)$/i.test(plural))
        return plural.slice(0, -2);
      if (
        /[^aeiou]ies$/i.test(plural) &&
        !/(?:cookies|brownies|pies|movies|smoothies)$/i.test(plural)
      )
        return `${plural.slice(0, -3)}y`;
      return stem;
    });
}

function massInGrams(measure: MeasureInput): number | undefined {
  const unit = measure.label.trim().toLowerCase();
  if (unit === 'g') return measure.quantity;
  if (unit === 'oz') return measure.quantity * GRAMS_PER_OUNCE;
  return undefined;
}

function volumeInMl(measure: MeasureInput): number | undefined {
  const unit = METRIC_VOLUMES_ML.find(
    (item) => item.label.toLowerCase() === measure.label.trim().toLowerCase(),
  );
  return unit ? measure.quantity * unit.ml : undefined;
}

/** All measures describe the same serving; volume only becomes mass with a measured mass equivalent. */
export function buildPortions(
  serving: MeasureInput,
  equivalents: MeasureInput[] = [],
): NewPortion[] {
  const measures = [serving, ...equivalents];
  const names = new Set<string>();
  for (const measure of measures) {
    const name = portionName(measure.quantity, measure.label);
    if (
      !Number.isFinite(measure.quantity) ||
      measure.quantity <= 0 ||
      !measure.label.trim()
    ) {
      throw new Error(
        'Each measure needs a positive amount and a unit or serving label.',
      );
    }
    if (names.has(name.toLowerCase()))
      throw new Error(`Duplicate measure: ${name}`);
    names.add(name.toLowerCase());
  }
  const masses = measures
    .map(massInGrams)
    .filter((mass): mass is number => mass !== undefined);
  if (!masses.length)
    throw new Error(
      'Add an equivalent weight in g or oz to calculate nutrients.',
    );
  const grams = masses[0];
  if (!Number.isFinite(grams) || grams <= 0)
    throw new Error('Invalid measured weight.');
  if (
    masses.some(
      (mass) =>
        !Number.isFinite(mass) ||
        Math.abs(mass - grams) > Math.max(grams, mass) * 0.001,
    )
  ) {
    throw new Error('Equivalent weights must describe the same serving.');
  }
  const volumes = measures
    .map(volumeInMl)
    .filter((volume): volume is number => volume !== undefined);
  if (
    volumes.some(
      (volume) =>
        !Number.isFinite(volume) ||
        Math.abs(volume - volumes[0]) > Math.max(volumes[0], volume) * 0.001,
    )
  ) {
    throw new Error('Equivalent volumes must describe the same serving.');
  }

  const portions: NewPortion[] = measures
    .filter(
      (measure, index) => index === 0 || massInGrams(measure) === undefined,
    )
    .map((measure, index) => ({
      name: portionName(measure.quantity, measure.label),
      grams,
      is_label_serving: index === 0,
    }));
  for (const measure of measures) {
    if (
      measure.quantity <= 1 ||
      massInGrams(measure) !== undefined ||
      volumeInMl(measure) !== undefined
    )
      continue;
    const name = portionName(1, singleItemLabel(measure.label));
    const weight = grams / measure.quantity;
    if (!Number.isFinite(weight) || weight <= 0)
      throw new Error('Invalid derived weight.');
    const existing = portions.find(
      (portion) => portion.name.toLowerCase() === name.toLowerCase(),
    );
    if (existing) {
      if (
        Math.abs(existing.grams - weight) >
        Math.max(existing.grams, weight) * 0.001
      )
        throw new Error(`Conflicting single-item measure: ${name}`);
      continue;
    }
    portions.push({ name, grams: weight, is_label_serving: false });
  }
  if (volumes.length) {
    const density = grams / volumes[0];
    for (const { label, ml } of METRIC_VOLUMES_ML) {
      const name = portionName(1, label);
      if (
        !portions.some(
          (portion) => portion.name.toLowerCase() === name.toLowerCase(),
        )
      ) {
        const weight = density * ml;
        if (!Number.isFinite(weight) || weight <= 0)
          throw new Error('Invalid derived weight.');
        portions.push({ name, grams: weight, is_label_serving: false });
      }
    }
  }
  return portions;
}

export function parseServingName(name: string): MeasureInput {
  const clean = name.replace(/\s*\([^)]*\b(?:g|oz)\b[^)]*\)/gi, '').trim();
  const match = /^(\d+(?:\.\d+)?|\d+\s*\/\s*\d+)\s+(.+)$/i.exec(clean);
  if (!match) return { quantity: 1, label: clean };
  const [top, bottom] = match[1].split('/').map(Number);
  return { quantity: bottom ? top / bottom : top, label: match[2] };
}
