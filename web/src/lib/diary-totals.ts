import { amount, type TodaySummary } from './api';

export const diaryNutrients = ['energy', 'protein', 'carbohydrate', 'fat'] as const;

export function diaryTotals(summary: TodaySummary, view: 'remaining' | 'consumed') {
  const target = summary.target;
  const goals = target ? [target.calories, target.protein_g, target.carbohydrate_g, target.fat_g] : [];
  return diaryNutrients.map((key, index) => {
    const consumed = amount(summary.diary.nutrients, key) ?? 0;
    return view === 'consumed' ? consumed : goals[index] === undefined ? undefined : goals[index] - consumed;
  });
}
