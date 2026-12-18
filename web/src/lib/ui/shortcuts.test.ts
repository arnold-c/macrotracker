import { describe, expect, it } from 'vitest';
import { matchChord, matchShortcut, chartRanges, helpKey, shortcutKeysFor, shortcutsFor, todayKey } from './shortcuts';
import calendar from '../diary/DiaryCalendar.svelte?raw';

const go = (keys: string, path: string, date = '') =>
  matchShortcut(keys.split(' '), path, date);

describe('contextual keyboard shortcuts', () => {
  it('preserves the selected diary date for logging', () => {
    expect(go('A', '/diary', '2026-01-02')).toEqual({ href: '/foods?date=2026-01-02' });
    expect(go('d', '/diary', '2026-01-02')).toEqual({ href: '/describe?date=2026-01-02' });
    expect(go('b', '/diary', '2026-01-02')).toEqual({ href: '/scan?date=2026-01-02' });
    expect(go('f', '/diary', '2026-01-02')).toEqual({ href: '/custom-food?date=2026-01-02' });
    expect(go('l', '/diary', '2026-01-02')).toEqual({
      href: '/custom-food?scan=label&date=2026-01-02',
    });
    expect(go('r', '/diary')).toEqual({ href: '/recipe' });
    expect(go('w', '/diary')).toEqual({ href: '/weight/new' });
  });
  it('leaves T to the diary calendar, which owns the selected day', () => {
    // Navigating to /diary from /diary keeps the page and its selected day.
    expect(go('t', '/diary')).toBeNull();
    const today = shortcutsFor('/diary')
      .flatMap((group) => group.shortcuts)
      .find((entry) => entry.keys.join() === todayKey);
    expect(today).toEqual({ keys: [todayKey], label: 'Jump to today' });
    expect(calendar).toContain('event.key.toUpperCase() === todayKey');
    expect(calendar).toContain('localDay(new Date())');
  });
  it('uses report navigation only within progress', () => {
    expect(go('w', '/balance')).toEqual({ href: '/weight' });
    expect(go('c', '/macros')).toEqual({ href: '/balance' });
    expect(go('a', '/foods')).toBeNull();
    expect(chartRanges).toEqual(['1W', '2W', '1M', '3M', '6M', '1Y', 'All time']);
  });
  it('returns to the overview from each report', () => {
    for (const report of ['/weight', '/expenditure', '/balance', '/macros', '/progress'])
      expect(go('o', report)).toEqual({ href: '/progress' });
    // G then O still goes to Goals & Programs.
    expect(go('g o', '/weight')).toEqual({ href: '/goals' });
    expect(go('o', '/diary')).toBeNull();
  });
  it('opens each report from the overview', () => {
    for (const overview of ['/', '/progress']) {
      expect(go('w', overview)).toEqual({ href: '/weight' });
      expect(go('e', overview)).toEqual({ href: '/expenditure' });
      expect(go('c', overview)).toEqual({ href: '/balance' });
      expect(go('m', overview)).toEqual({ href: '/macros' });
    }
  });
});

describe('go-to sequences', () => {
  it('waits for the second key, then navigates from any page', () => {
    expect(go('g', '/foods')).toBe('pending');
    expect(go('g d', '/foods')).toEqual({ href: '/diary' });
    expect(go('G P', '/library')).toEqual({ href: '/progress' });
    expect(go('g o', '/')).toEqual({ href: '/goals' });
    expect(go('g l', '/settings')).toEqual({ href: '/library' });
    expect(go('g s', '/weight')).toEqual({ href: '/settings' });
    expect(go('g t', '/diary')).toEqual({ href: '/tutorials' });
  });
  it('lets a sequence take precedence over single-key diary shortcuts', () => {
    expect(go('g d', '/diary', '2026-01-02')).toEqual({ href: '/diary' });
  });
  it('drops unknown sequences', () => {
    expect(go('g x', '/diary')).toBeNull();
  });
});

describe('⌘/Ctrl chords', () => {
  const press = (key: string, modifiers: { metaKey?: boolean; ctrlKey?: boolean; isComposing?: boolean } = {}) =>
    matchChord({ key, metaKey: false, ctrlKey: false, isComposing: false, ...modifiers });
  it('opens Settings with ⌘ or Ctrl comma, as in native Mac apps', () => {
    expect(press(',', { metaKey: true })).toEqual({ href: '/settings' });
    expect(press(',', { ctrlKey: true })).toEqual({ href: '/settings' });
  });
  it('toggles the command palette with ⌘ or Ctrl K', () => {
    expect(press('k', { metaKey: true })).toBe('palette');
    expect(press('K', { ctrlKey: true })).toBe('palette');
  });
  it('ignores plain keys, composition and other chords', () => {
    expect(press(',')).toBeNull();
    expect(press(',', { metaKey: true, isComposing: true })).toBeNull();
    expect(press('s', { metaKey: true })).toBeNull();
  });
  it('lists the Settings chord in the help', () => {
    const labels = shortcutsFor('/diary')
      .find((group) => group.title === 'Anywhere')
      ?.shortcuts.map((entry) => `${entry.keys.join(' ')}: ${entry.label}`);
    expect(labels).toContain('\u2318/Ctrl ,: Settings');
  });
});

describe('shortcut help', () => {
  const titles = (path: string) => shortcutsFor(path).map((group) => group.title);
  it('lists only the groups available on the current page', () => {
    expect(titles('/diary')).toEqual(['Anywhere', 'Go to', 'Diary']);
    expect(titles('/weight')).toEqual(['Anywhere', 'Go to', 'Progress reports', 'Progress charts']);
    // The overview has report links and periods but no navigable charts.
    expect(titles('/')).toEqual(['Anywhere', 'Go to', 'Progress reports', 'Progress overview']);
    expect(titles('/library')).toEqual(['Anywhere', 'Go to']);
  });
  it('documents help and page-level keys without navigating', () => {
    const labels = (path: string) =>
      shortcutsFor(path).flatMap((group) => group.shortcuts.map((entry) => entry.label));
    expect(labels('/library')).toContain('Show keyboard shortcuts');
    expect(labels('/macros')).toContain('Move charts to today');
    expect(labels('/diary')).toContain('Previous or next day');
    expect(go(helpKey, '/diary')).toBeNull();
  });
  it('finds desktop hints for links, preferring go-to keys', () => {
    expect(shortcutKeysFor('/diary?date=2026-01-02', '/diary')).toEqual(['G', 'D']);
    expect(shortcutKeysFor('/progress', '/library')).toEqual(['G', 'P']);
    expect(shortcutKeysFor('/foods?date=2026-01-02', '/diary')).toEqual(['A']);
    expect(shortcutKeysFor('/recipe', '/diary')).toEqual(['R']);
    // The label scan and plain custom food share a page but not a key.
    expect(shortcutKeysFor('/custom-food', '/diary')).toEqual(['F']);
    expect(shortcutKeysFor('/custom-food?scan=label', '/diary')).toEqual(['L']);
    expect(shortcutKeysFor('/custom-food?date=2026-01-02&scan=label', '/diary')).toEqual(['L']);
    // Add-item keys only work in the diary, so other pages show no hint.
    expect(shortcutKeysFor('/foods', '/library')).toBeNull();
  });
  it('never assigns one key sequence to two destinations on a page', () => {
    for (const path of ['/', '/diary', '/weight', '/library']) {
      const keys = shortcutsFor(path)
        .flatMap((group) => group.shortcuts)
        .filter((entry) => entry.href)
        .map((entry) => entry.keys.join(' '));
      expect(new Set(keys).size).toBe(keys.length);
    }
  });
});
