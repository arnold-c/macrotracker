// Positive values indicate a calorie surplus; negative values a deficit.
export interface ExpenditureDay {
  date: string;
  kcal: number | null;
  lower50: number | null;
  upper50: number | null;
  lower80: number | null;
  upper80: number | null;
  updated: boolean;
  intake_kcal: number | null;
}

export function deficitPoints(days: ExpenditureDay[]) {
  return days.map(day => {
    const intake = day.intake_kcal;
    const value = intake === null || day.kcal === null ? null : intake - day.kcal;
    const band = (lower: number | null, upper: number | null) => ({
      date: day.date,
      lower: intake === null || upper === null ? null : intake - upper,
      upper: intake === null || lower === null ? null : intake - lower
    });
    return { date: day.date, value, updated: day.updated, band50: band(day.lower50, day.upper50), band80: band(day.lower80, day.upper80) };
  });
}

export function splitEstimate<T extends { date: string; value: number | null; updated: boolean }>(points: T[]) {
  return {
    solid: points.map((p, i) => ({ date: p.date, value: p.updated ? p.value : points[i + 1]?.updated === false ? p.value : null })),
    sparse: points.map((p, i) => ({ date: p.date, value: !p.updated ? p.value : points[i + 1]?.updated === false ? p.value : null }))
  };
}
