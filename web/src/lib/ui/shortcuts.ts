import { isProgressOverview, isProgressReport } from '../progress/progress-chart-view';
import { chartRanges } from '../progress/charts/chart-ranges';

export { chartRanges };

/** Opens the shortcut help for the current page. */
export const helpKey = '?';
/** Handled by the diary calendar and charts, which own their selected dates. */
export const todayKey = 'T';
/** With ⌘ or Ctrl: open the command palette, or Settings as in native Mac apps. */
export const paletteKey = 'K';
export const settingsKey = ',';
const chord = (key: string) => `\u2318/Ctrl ${key}`;

/**
 * Keys are pressed one after another; `href` makes the shortcut navigate.
 * Entries without `href` are handled elsewhere and listed only for help.
 */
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
const onDate = (path: string) => (date: string) =>
  `${path}${path.includes('?') ? '&' : '?'}date=${date}`;

export const shortcutGroups: ShortcutGroup[] = [
  {
    title: 'Anywhere',
    appliesTo: () => true,
    shortcuts: [
      { keys: [helpKey], label: 'Show keyboard shortcuts' },
      { keys: [chord(paletteKey)], label: 'Command palette' },
      { keys: [chord(settingsKey)], label: 'Settings' },
    ],
  },
  {
    title: 'Go to',
    appliesTo: () => true,
    shortcuts: [
      { keys: ['G', 'D'], label: 'Diary', href: to('/diary') },
      { keys: ['G', 'P'], label: 'Progress', href: to('/progress') },
      { keys: ['G', 'O'], label: 'Goals & Programs', href: to('/goals') },
      { keys: ['G', 'L'], label: 'Library', href: to('/library') },
      { keys: ['G', 'S'], label: 'Settings', href: to('/settings') },
      { keys: ['G', 'T'], label: 'Tutorials', href: to('/tutorials') },
    ],
  },
  {
    title: 'Diary',
    appliesTo: (path) => path === '/diary',
    shortcuts: [
      { keys: ['A'], label: 'Add food to diary', href: onDate('/foods') },
      { keys: ['D'], label: 'Describe food', href: onDate('/describe') },
      { keys: ['B'], label: 'Scan barcode', href: onDate('/scan') },
      { keys: ['F'], label: 'Create custom food', href: onDate('/custom-food') },
      {
        keys: ['L'],
        label: 'Scan food label',
        href: onDate('/custom-food?scan=label'),
      },
      { keys: ['R'], label: 'Create recipe', href: to('/recipe') },
      { keys: ['W'], label: 'Add weigh-in', href: to('/weight/new') },
      { keys: [todayKey], label: 'Jump to today' },
      { keys: ['\u2190/\u2192'], label: 'Previous or next day' },
    ],
  },
  {
    title: 'Progress reports',
    appliesTo: (path) => isProgressOverview(path) || isProgressReport(path),
    shortcuts: [
      { keys: ['O'], label: 'Overview', href: to('/progress') },
      { keys: ['W'], label: 'Weight', href: to('/weight') },
      { keys: ['E'], label: 'Expenditure', href: to('/expenditure') },
      { keys: ['C'], label: 'Calorie balance', href: to('/balance') },
      { keys: ['M'], label: 'Macros', href: to('/macros') },
    ],
  },
  {
    title: 'Progress overview',
    appliesTo: isProgressOverview,
    shortcuts: [
      { keys: ['1\u20137'], label: `Overview period: ${chartRanges.join(', ')}` },
    ],
  },
  {
    title: 'Progress charts',
    appliesTo: (path) => isProgressReport(path) && !isProgressOverview(path),
    shortcuts: [
      { keys: [todayKey], label: 'Move charts to today' },
      { keys: ['1\u20137'], label: `Chart range: ${chartRanges.join(', ')}` },
      { keys: ['\u2190/\u2192'], label: 'Earlier or later dates' },
    ],
  },
];

/** Shortcut groups available on a page, in display order. */
export function shortcutsFor(path: string): ShortcutGroup[] {
  return shortcutGroups.filter((group) => group.appliesTo(path));
}

/** A destination without its diary date and time, which only preset the page. */
function destination(href: string): string {
  const [pathname, query = ''] = href.split('?');
  const params = new URLSearchParams(query);
  params.delete('date');
  params.delete('time');
  params.sort();
  return params.size ? `${pathname}?${params}` : pathname;
}

/** Keys that open `target` (ignoring its date and time) from `path`, if any. */
export function shortcutKeysFor(target: string, path: string): string[] | null {
  const entry = shortcutsFor(path)
    .flatMap((group) => group.shortcuts)
    .find((shortcut) => shortcut.href && destination(shortcut.href('')) === destination(target));
  return entry?.keys ?? null;
}

/** A destination, `'pending'` while a key sequence is incomplete, or no match. */
export type ShortcutMatch = { href: string } | 'pending' | null;

const startsWith = (keys: string[], prefix: string[]) =>
  prefix.every((key, index) => keys[index] === key);

export function matchShortcut(
  pressed: string[],
  path: string,
  date: string,
): ShortcutMatch {
  const keys = pressed.map((key) => key.toUpperCase());
  const candidates = shortcutsFor(path)
    .flatMap((group) => group.shortcuts)
    .filter((entry) => entry.href && startsWith(entry.keys, keys));
  const exact = candidates.find((entry) => entry.keys.length === keys.length);
  if (exact?.href) return { href: exact.href(date) };
  return candidates.length ? 'pending' : null;
}

/** The palette, a destination, or no match. */
export type ChordMatch = 'palette' | { href: string } | null;

/** A ⌘/Ctrl chord, which works even while typing, as in native apps. */
export function matchChord(
  event: Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'isComposing'>,
): ChordMatch {
  if (!(event.metaKey || event.ctrlKey) || event.isComposing) return null;
  const key = event.key.toUpperCase();
  if (key === paletteKey) return 'palette';
  if (key === settingsKey) return { href: '/settings' };
  return null;
}

export function ignoresShortcuts(event: KeyboardEvent): boolean {
  return event.defaultPrevented || event.repeat || event.isComposing || event.altKey ||
    !!(event.target instanceof Element && event.target.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"]), dialog[open], [role="dialog"]'));
}

/** A plain key press for shortcuts: not typing, a browser chord or behind a dialog. */
export function acceptsShortcut(event: KeyboardEvent): boolean {
  return !event.metaKey && !event.ctrlKey && !ignoresShortcuts(event) &&
    !document.querySelector('dialog[open], [role="dialog"]');
}
