import { reportColors } from './report-colors';

export type MacroKey = 'protein_g' | 'carbohydrate_g' | 'fat_g';
export interface MacroDay {
  date: string;
  intake: Record<MacroKey, number | null>;
  target: Record<MacroKey, number | null>;
}
export const macroReports: { key: MacroKey; label: string; color: string }[] = [
  { key: 'protein_g', label: 'Protein', color: 'var(--macro-protein)' },
  { key: 'carbohydrate_g', label: 'Carbohydrate', color: 'var(--macro-carbs)' },
  { key: 'fat_g', label: 'Fat', color: 'var(--macro-fat)' },
];

/** Missing intake/targets remain gaps, never fabricated zero consumption. */
export function macroSeries(
  days: MacroDay[],
  key: MacroKey,
  balance: boolean,
  color: string,
) {
  if (balance)
    return [
      {
        label: 'Surplus (+) / deficit (−)',
        signed: true,
        color,
        points: days.map((day) => ({
          date: day.date,
          value:
            day.intake[key] === null || day.target[key] === null
              ? null
              : day.intake[key]! - day.target[key]!,
        })),
      },
    ];
  return [
    {
      label: 'Daily intake',
      color,
      intake: true,
      points: days.map((day) => ({ date: day.date, value: day.intake[key] })),
    },
    {
      label: 'Daily target',
      color: reportColors.target,
      dashed: true,
      points: days.map((day) => ({ date: day.date, value: day.target[key] })),
    },
  ];
}
