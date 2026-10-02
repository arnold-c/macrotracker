import type { MeasureInput } from './custom-portions';

/** Original workbook amounts describe the whole exported serving, not one unit. */
export interface CustomFoodImport {
  name: string;
  grams: number | null;
  servings: number;
  serving: string;
  nutrients: Record<string, number>;
}
export function customFoodImportDraft(row: CustomFoodImport): {
  name: string;
  serving: MeasureInput;
  equivalents: MeasureInput[];
  values: Record<string, string>;
} {
  const serving = { quantity: row.servings, label: row.serving || 'serving' };
  const massOnly = ['g', 'oz'].includes(serving.label.trim().toLowerCase());
  return {
    name: row.name,
    serving,
    equivalents: massOnly ? [] : [{ quantity: row.grams ?? 0, label: 'g' }],
    values: Object.fromEntries(
      Object.entries(row.nutrients).map(([key, value]) => [key, String(value)]),
    ),
  };
}
