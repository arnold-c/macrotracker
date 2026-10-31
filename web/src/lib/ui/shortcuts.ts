import { isProgressReport } from '../progress/progress-chart-view';

export const chartRanges = ['1W', '2W', '1M', '3M', '6M', '1Y', 'All time'] as const;

/** Keys are pressed one after another; `href` makes the shortcut navigate. */
export interface Shortcut {
  keys: string[];
  label: string;
  href?: (date: string) => string;
}

export interface ShortcutGroup {
  title: string;
  appliesTo: (path: string) => boolean;
  shortcuts: Shortcut[];
}

const to = (path: string) => () => path;
const onDate = (path: string) => (date: string) => `${path}?date=${date}`;

export const shortcutGroups: ShortcutGroup[] = [
  {
    title: 'Diary',
    appliesTo: (path) => path === '/diary',
    shortcuts: [
      { keys: ['A'], label: 'Add food to diary', href: onDate('/foods') },
      { keys: ['D'], label: 'Describe food', href: onDate('/describe') },
      { keys: ['W'], label: 'Add weigh-in', href: to('/weight/new') },
      { keys: ['T'], label: 'Jump to today', href: to('/diary') },
    ],
  },
  {
    title: 'Progress reports',
    appliesTo: isProgressReport,
    shortcuts: [
      { keys: ['W'], label: 'Weight', href: to('/weight') },
      { keys: ['E'], label: 'Expenditure', href: to('/expenditure') },
      { keys: ['C'], label: 'Calorie balance', href: to('/balance') },
      { keys: ['M'], label: 'Macros', href: to('/macros') },
    ],
  },
];

export function shortcut(key: string, path: string, date: string): string | null {
  const pressed = key.toUpperCase();
  const match = shortcutGroups
    .filter((group) => group.appliesTo(path))
    .flatMap((group) => group.shortcuts)
    .find((entry) => entry.href && entry.keys.length === 1 && entry.keys[0] === pressed);
  return match?.href?.(date) ?? null;
}

export function ignoresShortcuts(event: KeyboardEvent): boolean {
  return event.defaultPrevented || event.repeat || event.isComposing || event.altKey ||
    !!(event.target instanceof Element && event.target.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"]), dialog[open], [role="dialog"]'));
}
