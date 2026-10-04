import { isProgressReport } from '../progress/progress-chart-view';

export const chartRanges = ['1W', '2W', '1M', '3M', '6M', '1Y', 'All time'] as const;
export function shortcut(key: string, path: string, date: string): string | null {
  const k = key.toLowerCase();
  if (path === '/diary') {
    return ({ a: `/foods?date=${date}`, d: `/describe?date=${date}`, t: '/diary', w: '/weight/new' } as Record<string, string>)[k] ?? null;
  }
  if (isProgressReport(path)) {
    return ({ w: '/weight', e: '/expenditure', c: '/balance', m: '/macros' } as Record<string, string>)[k] ?? null;
  }
  return null;
}
export function ignoresShortcuts(event: KeyboardEvent): boolean {
  return event.defaultPrevented || event.repeat || event.isComposing || event.altKey ||
    !!(event.target instanceof Element && event.target.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"]), dialog[open], [role="dialog"]'));
}
