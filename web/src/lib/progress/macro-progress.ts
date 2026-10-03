export type MacroKey = 'protein_g' | 'carbohydrate_g' | 'fat_g';
export interface MacroDay {
  date: string;
  intake: Record<MacroKey, number | null>;
  target: Record<MacroKey, number | null>;
}
export const macroReports: { key: MacroKey; label: string; color: string }[] = [
  { key: 'protein_g', label: 'Protein', color: '#8a3b2e' },
  { key: 'carbohydrate_g', label: 'Carbohydrate', color: '#a37d22' },
  { key: 'fat_g', label: 'Fat', color: '#3f6785' },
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
      color: '#4d5b51',
      dashed: true,
      points: days.map((day) => ({ date: day.date, value: day.target[key] })),
    },
  ];
}
