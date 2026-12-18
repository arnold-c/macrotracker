import { writable } from 'svelte/store';

/** A device-local appearance choice; `system` follows the OS setting. */
export type ThemePreference = 'light' | 'dark' | 'system';
export type Theme = 'light' | 'dark';

// app.html reads the same key before first paint to avoid a flash.
export const themeStorageKey = 'theme';
const darkQuery = '(prefers-color-scheme: dark)';

/** Browser chrome colours; they match `--bg` in app.css. */
export const themeColours: Record<Theme, string> = {
  light: '#f3f4f7',
  dark: '#0a0b0f',
};

export const parseThemePreference = (
  value: string | null | undefined,
): ThemePreference =>
  value === 'light' || value === 'dark' ? value : 'system';

export const resolveTheme = (
  preference: ThemePreference,
  systemDark: boolean,
): Theme =>
  preference === 'system' ? (systemDark ? 'dark' : 'light') : preference;

/** The header toggle always switches to the opposite of what is shown. */
export const oppositeTheme = (theme: Theme): Theme =>
  theme === 'dark' ? 'light' : 'dark';

export const themePreference = writable<ThemePreference>('system');
export const activeTheme = writable<Theme>('light');

function readPreference(): ThemePreference {
  try {
    return parseThemePreference(localStorage.getItem(themeStorageKey));
  } catch {
    return 'system';
  }
}

function apply(theme: Theme) {
  const root = document.documentElement;
  root.dataset.theme = theme;
  document
    .querySelector('meta[name="theme-color"]')
    ?.setAttribute('content', themeColours[theme]);
  activeTheme.set(theme);
}

let current: ThemePreference = 'system';
const systemDark = () => matchMedia(darkQuery).matches;

/** Load the saved choice and follow OS changes while it is `system`. */
export function startTheme(): () => void {
  current = readPreference();
  themePreference.set(current);
  apply(resolveTheme(current, systemDark()));
  const media = matchMedia(darkQuery);
  const follow = () => {
    if (current === 'system') apply(resolveTheme(current, media.matches));
  };
  media.addEventListener('change', follow);
  return () => media.removeEventListener('change', follow);
}

export function setThemePreference(preference: ThemePreference) {
  current = preference;
  themePreference.set(preference);
  try {
    if (preference === 'system') localStorage.removeItem(themeStorageKey);
    else localStorage.setItem(themeStorageKey, preference);
  } catch {
    /* storage unavailable: the choice lasts for this page only */
  }
  apply(resolveTheme(preference, systemDark()));
}
