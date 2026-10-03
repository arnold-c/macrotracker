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
  return days.map((day) => {
    const intake = day.intake_kcal;
    const value =
      intake === null || day.kcal === null ? null : intake - day.kcal;
    const band = (lower: number | null, upper: number | null) => ({
      date: day.date,
      lower: intake === null || upper === null ? null : intake - upper,
      upper: intake === null || lower === null ? null : intake - lower,
    });
    return {
      date: day.date,
      value,
      updated: day.updated,
      band50: band(day.lower50, day.upper50),
      band80: band(day.lower80, day.upper80),
    };
  });
}

/** Split into inferred (solid) and carried (dashed) lines. Each transition
 * point is shared: inferred → carried joins the dashed line, carried →
 * inferred joins the solid line, so the two never leave a gap. */
export function splitEstimate<
  T extends { date: string; value: number | null; updated: boolean },
>(points: T[]) {
  return {
    solid: points.map((p, i) => ({
      date: p.date,
      value: p.updated
        ? p.value
        : points[i + 1]?.updated === true
          ? p.value
          : null,
    })),
    sparse: points.map((p, i) => ({
      date: p.date,
      value: !p.updated
        ? p.value
        : points[i + 1]?.updated === false
          ? p.value
          : null,
    })),
  };
}

/** A carried estimate holds its mean and widening interval until the next
 * inferred day. Repeat the last carried day on that date so the line and
 * intervals step vertically to the update instead of sloping across the
 * preceding day. The repeat is only a corner of the step, not an estimate
 * for that date, so it is flagged to carry no marker. */
export function carrySteps<
  T extends { date: string; kcal: number | null; updated: boolean },
>(days: T[]): (T & { stepCorner?: true })[] {
  return days.flatMap((day, i) => {
    const previous = days[i - 1];
    return day.updated &&
      previous &&
      !previous.updated &&
      previous.kcal !== null &&
      day.kcal !== null
      ? [{ ...previous, date: day.date, stepCorner: true as const }, day]
      : [day];
  });
}
