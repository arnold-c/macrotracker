import { balanceTargetPoints, type BalanceDay } from './balance-target';
import type { ProgramSummary } from './programs';
import {
  carrySteps,
  deficitPoints,
  splitEstimate,
  type ExpenditureDay,
} from './deficit';
import { reportColors } from './report-colors';
export type ExpenditurePoint = ExpenditureDay & {
  reference_kcal?: number | null;
};
export function expenditureSeries(points: ExpenditurePoint[]) {
  const stepped = carrySteps(points);
  const lines = splitEstimate(
    stepped.map((p) => ({ date: p.date, value: p.kcal, updated: p.updated })),
  );
  return [
    {
      label: 'Logged calories',
      color: reportColors.intake,
      intake: true,
      points: points.map((p) => ({ date: p.date, value: p.intake_kcal })),
    },
    {
      label: 'Inferred expenditure (50% and 80% intervals)',
      hoverLabel: 'Inferred expenditure',
      color: reportColors.expenditure,
      estimate: true,
      points: lines.solid.map((p, i) =>
        stepped[i].stepCorner ? { ...p, marker: false } : p,
      ),
      band: stepped.map((p) => ({
        date: p.date,
        lower: p.lower80,
        upper: p.upper80,
      })),
      innerBand: stepped.map((p) => ({
        date: p.date,
        lower: p.lower50,
        upper: p.upper50,
      })),
    },
    {
      label: 'Prior / carried estimate',
      hoverLabel: 'Inferred expenditure',
      color: reportColors.expenditure,
      estimate: true,
      dashed: true,
      points: lines.sparse,
    },
    {
      label: 'MacroFactor export (reference only)',
      hoverLabel: 'MacroFactor reference',
      optional: true,
      color: reportColors.reference,
      background: true,
      points: points.map((p) => ({
        date: p.date,
        value: p.reference_kcal ?? null,
      })),
    },
  ];
}
export function balanceSeries(
  days: BalanceDay[],
  programs: ProgramSummary[] = [],
) {
  const balance = deficitPoints(days);
  const lines = splitEstimate(balance);
  return [
    {
      label: 'Estimated surplus (+) / deficit (−)',
      hoverLabel: 'Estimated surplus / deficit',
      signed: true,
      color: reportColors.balance,
      estimate: true,
      points: lines.solid,
      band: balance.map((p) => p.band80),
      innerBand: balance.map((p) => p.band50),
    },
    {
      label: 'Sparse evidence (carried expenditure)',
      hoverLabel: 'Estimated surplus / deficit',
      signed: true,
      color: reportColors.balance,
      estimate: true,
      dashed: true,
      points: lines.sparse,
    },
    {
      label: 'Program goal surplus (+) / deficit (−)',
      hoverLabel: 'Program goal balance',
      signed: true,
      color: reportColors.target,
      dashed: true,
      points: balanceTargetPoints(days, programs),
    },
  ];
}
