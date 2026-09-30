import { amount, type TodaySummary } from './api';

export const diaryNutrients = ['energy', 'protein', 'carbohydrate', 'fat'] as const;

/**
 * Highlight colour for calories against the target, from `remaining` kcal (negative when over).
 * Nothing until within 500 kcal; then yellow darkening as the target nears; once over,
 * burgundy darkening with every further 50 kcal (capped at 500 over).
 */
export function calorieTone(remaining: number): string | undefined {
  if (remaining > 500) return undefined;
  if (remaining >= 0) return `hsl(45 85% ${Math.round(58 - 20 * (1 - remaining / 500))}%)`;
  const steps = Math.min(10, Math.floor(-remaining / 50));
  return `hsl(350 62% ${40 - steps * 2.5}%)`;
}

/** Fraction of each target consumed (0 when nothing eaten), or undefined without a target. May exceed 1. */
export function diaryProgress(summary: TodaySummary) {
  const target = summary.target;
  const goals = target ? [target.calories, target.protein_g, target.carbohydrate_g, target.fat_g] : [];
  return diaryNutrients.map((key, index) =>
    goals[index] ? (amount(summary.diary.nutrients, key) ?? 0) / goals[index] : undefined);
}

export function diaryTotals(summary: TodaySummary, view: 'remaining' | 'consumed') {
  const target = summary.target;
  const goals = target ? [target.calories, target.protein_g, target.carbohydrate_g, target.fat_g] : [];
  return diaryNutrients.map((key, index) => {
    const consumed = amount(summary.diary.nutrients, key) ?? 0;
    return view === 'consumed' ? consumed : goals[index] === undefined ? undefined : goals[index] - consumed;
  });
}
