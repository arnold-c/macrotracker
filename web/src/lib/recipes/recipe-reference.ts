/** The imported recipe a manual rebuild is being compared against. */
export interface RecipeReference {
  ingredients: string;
  grams: number | null;
  servings: number;
  nutrients: Record<string, number>;
}

export const referenceMacros = [
  { key: 'energy', label: 'Calories', unit: 'kcal' },
  { key: 'protein', label: 'Protein', unit: 'g' },
  { key: 'carbohydrate', label: 'Carbs', unit: 'g' },
  { key: 'fat', label: 'Fat', unit: 'g' },
  { key: 'fibre', label: 'Fibre', unit: 'g' },
  { key: 'sugars', label: 'Sugars', unit: 'g' },
];

export function referenceLines(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

const words = (text: string) =>
  text
    .toLowerCase()
    .replace(/\([^)]*\)/g, ' ')
    .split(/[^a-z]+/)
    .filter((w) => w.length > 2)
    .map((w) => w.replace(/(?:es|s)$/, ''));

/**
 * The imported line an AI item most likely came from: best word overlap, or the
 * same position when the AI kept one item per line. Undefined when unsure.
 */
export function matchingLine(
  lines: string[],
  search: string,
  index: number,
  itemCount: number,
): string | undefined {
  const wanted = new Set(words(search));
  let best: { line: string; score: number } | undefined;
  for (const line of lines) {
    const found = words(line);
    const score =
      found.filter((w) => wanted.has(w)).length /
      Math.max(found.length, wanted.size, 1);
    if (score > 0 && (!best || score > best.score)) best = { line, score };
  }
  return best?.line ?? (lines.length === itemCount ? lines[index] : undefined);
}
