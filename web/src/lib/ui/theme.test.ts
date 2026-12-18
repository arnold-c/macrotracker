import { describe, expect, it } from 'vitest';
import {
  coloursStorageKey,
  oppositeTheme,
  parseThemePreference,
  resolveTheme,
  themeColours,
  themeStorageKey,
} from './theme';
import html from '../../app.html?raw';
// The browser project's types omit Node; Vitest provides this test-only API.
// @ts-expect-error Node type declarations are not installed in this project.
import { readFileSync } from 'node:fs';

const styles = readFileSync(new URL('../../app.css', import.meta.url), 'utf8');

describe('theme preference', () => {
  it('only accepts explicit light or dark, otherwise follows the system', () => {
    expect(parseThemePreference('light')).toBe('light');
    expect(parseThemePreference('dark')).toBe('dark');
    for (const value of [null, undefined, '', 'system', 'blue'])
      expect(parseThemePreference(value)).toBe('system');
  });

  it('resolves system to the OS setting and keeps explicit choices', () => {
    expect(resolveTheme('system', true)).toBe('dark');
    expect(resolveTheme('system', false)).toBe('light');
    expect(resolveTheme('light', true)).toBe('light');
    expect(resolveTheme('dark', false)).toBe('dark');
  });

  it('toggles to the opposite of the shown theme', () => {
    expect(oppositeTheme('light')).toBe('dark');
    expect(oppositeTheme('dark')).toBe('light');
  });
});

describe('first paint', () => {
  it('sets the theme from the same storage key before the app loads', () => {
    const script = html.slice(
      html.indexOf('<script>'),
      html.indexOf('</script>'),
    );
    expect(script).toContain(`localStorage.getItem('${themeStorageKey}')`);
    expect(script).toContain('prefers-color-scheme: dark');
    expect(script).toContain('dataset.theme');
    // Custom colour schemes are applied before paint from the same keys.
    expect(coloursStorageKey('dark')).toBe('theme-colours-dark');
    expect(script).toContain(
      "localStorage.getItem('theme-colours-' + root.dataset.theme)",
    );
    expect(html.indexOf('<script>')).toBeLessThan(
      html.indexOf('%sveltekit.head%'),
    );
  });

  it('matches the browser chrome colour to each page background', () => {
    const background = (block: string) =>
      block.match(/\n\s+--bg:\s*(#[0-9a-f]{6});/)?.[1];
    const light = styles.slice(styles.indexOf(':root {'));
    const dark = styles.slice(styles.indexOf(":root[data-theme='dark'] {"));
    expect(background(light)).toBe(themeColours.light);
    expect(background(dark)).toBe(themeColours.dark);
  });
});
