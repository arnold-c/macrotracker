import { amount, type TodaySummary } from '../api';
import { balanceTone, toneColors } from './calendar-balance';

export const diaryNutrients = [
  'energy',
  'protein',
  'carbohydrate',
  'fat',
] as const;

/** Highlight colour for the day's calories, matching the calendar bands; undefined without a target. */
export function calorieColor(summary: TodaySummary): string | undefined {
  const tone = balanceTone({
    intake_kcal: amount(summary.diary.nutrients, 'energy') ?? 0,
    target_kcal: summary.target?.calories ?? null,
  });
  return tone && toneColors[tone];
}

/** Fraction of each target consumed (0 when nothing eaten), or undefined without a target. May exceed 1. */
export function diaryProgress(summary: TodaySummary) {
  const target = summary.target;
  const goals = target
    ? [target.calories, target.protein_g, target.carbohydrate_g, target.fat_g]
    : [];
  return diaryNutrients.map((key, index) =>
    goals[index]
      ? (amount(summary.diary.nutrients, key) ?? 0) / goals[index]
      : undefined,
  );
}

export function diaryTotals(
  summary: TodaySummary,
  view: 'remaining' | 'consumed',
) {
  const target = summary.target;
  const goals = target
    ? [target.calories, target.protein_g, target.carbohydrate_g, target.fat_g]
    : [];
  return diaryNutrients.map((key, index) => {
    const consumed = amount(summary.diary.nutrients, key) ?? 0;
    return view === 'consumed'
      ? consumed
      : goals[index] === undefined
        ? undefined
        : goals[index] - consumed;
  });
}
