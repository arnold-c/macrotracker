export type DayBalance = {
  date: string;
  intake_kcal: number | null;
  target_kcal: number | null;
};
export type BalanceTone = 'deficit' | 'on-target' | 'mild-surplus' | 'surplus';

/** Upper limit of the "mild surplus" band; also where the diary's calorie shading tops out. */
export const SURPLUS_LIMIT = 500;

/**
 * Colour band for a day from calories eaten against target:
 * deficit (> 300 under), on target (300 under to 50 over), mild surplus (50 to 500 over), surplus (> 500 over).
 * Undefined when intake or target is unknown.
 */
export function balanceTone({
  intake_kcal,
  target_kcal,
}: Pick<DayBalance, 'intake_kcal' | 'target_kcal'>): BalanceTone | undefined {
  if (intake_kcal === null || target_kcal === null) return undefined;
  const over = intake_kcal - target_kcal;
  if (over < -300) return 'deficit';
  if (over <= 50) return 'on-target';
  if (over <= SURPLUS_LIMIT) return 'mild-surplus';
  return 'surplus';
}

/** Saturated shades of the calendar hues, readable as text and bars in the diary overview.
 * CSS variables, so they follow the active theme. */
export const toneColors: Record<BalanceTone, string> = {
  deficit: 'var(--tone-deficit)',
  'on-target': 'var(--tone-on-target)',
  'mild-surplus': 'var(--tone-mild-surplus)',
  surplus: 'var(--tone-surplus)',
};

/** First day of the previous month to last day of the next month (at most 93 days). */
export function monthWindow(day: string): [string, string] {
  const year = Number(day.slice(0, 4));
  const month = Number(day.slice(5, 7)) - 1;
  const iso = (date: Date) => date.toISOString().slice(0, 10);
  return [
    iso(new Date(Date.UTC(year, month - 1, 1))),
    iso(new Date(Date.UTC(year, month + 2, 0))),
  ];
}

export const balanceTones = (days: DayBalance[]): Record<string, BalanceTone> =>
  Object.fromEntries(
    days.flatMap((day) => {
      const tone = balanceTone(day);
      return tone ? [[day.date, tone]] : [];
    }),
  );
