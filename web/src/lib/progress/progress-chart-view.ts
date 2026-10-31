import { getContext } from 'svelte';
import type { ChartSession } from './charts/chart-interaction.svelte';

export const progressChartViewKey = Symbol('progress-chart-view');
export type ProgressChartSession = ChartSession;

/** Only report pages opt in to this visit's retained view and 1M default. */
export function reportChartOptions() {
  return {
    viewSession: getContext<ProgressChartSession | undefined>(progressChartViewKey),
    defaultRange: '1M' as const,
  };
}

export function isProgressReport(path: string): boolean {
  return [
    '/progress',
    '/weight',
    '/expenditure',
    '/balance',
    '/macros',
  ].includes(path.replace(/\/$/, ''));
}

/** The Progress overview, served at the app root and at `/progress`. */
export function isProgressOverview(path: string): boolean {
  return path === '/' || path.replace(/\/$/, '') === '/progress';
}

/** A new visit starts fresh; navigation between reports preserves the view. */
export function enterProgressReports(
  session: ProgressChartSession,
  from: string,
  to: string,
): void {
  if (!isProgressReport(from) && isProgressReport(to)) session.view = null;
}
