export interface ProgramSummary {
  id: string;
  started_on: string;
  ended_on: string | null;
  report_end: string;
  duration_days: number;
  goal: {
    target_weight_kg: number | null;
    rate_kg_week: number;
    rate_percent_week: number | null;
    protein_g_kg: number;
    fat_g_kg: number;
    prior_mean: number | null;
    prior_sd: number | null;
  } | null;
  starting_weight_kg: number | null;
  ending_weight_kg: number | null;
  weight_change_kg: number | null;
  starting_expenditure: number | null;
  ending_expenditure: number | null;
  expenditure_change: number | null;
  logged_days: number;
}
export interface ProgramSpan {
  id: string;
  started_on: string;
  ended_on: string | null;
  report_end: string;
}
export function programColor(id: string): string {
  const colors = ['#2563eb', '#b45309', '#7c3aed', '#0f766e', '#be185d'];
  return colors[
    Array.from(id).reduce(
      (hash, letter) => (hash * 31 + letter.charCodeAt(0)) >>> 0,
      0,
    ) % colors.length
  ];
}
export const programLabel = (program: ProgramSpan) =>
  program.id === 'default'
    ? 'Default maintenance'
    : `Program ${program.started_on}`;
export function visiblePrograms(
  programs: ProgramSpan[],
  start: string,
  end: string,
) {
  return programs
    .filter(
      (program) => program.started_on <= end && program.report_end >= start,
    )
    .map((program) => ({
      ...program,
      from: program.started_on < start ? start : program.started_on,
      until: program.report_end > end ? end : program.report_end,
      color: programColor(program.id),
      label: programLabel(program),
    }));
}
