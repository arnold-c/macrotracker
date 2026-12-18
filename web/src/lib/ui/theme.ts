import { writable } from 'svelte/store';
import {
  activeScheme,
  builtInSchemes,
  colourTokens,
  parseSchemeState,
  schemeOverrides,
  type SchemeState,
} from './colour-schemes';

/** A device-local appearance choice; `system` follows the OS setting. */
export type ThemePreference = 'light' | 'dark' | 'system';
export type Theme = 'light' | 'dark';

// app.html reads these keys before first paint to avoid a flash.
export const themeStorageKey = 'theme';
export const schemeStorageKey = 'colour-schemes';
/** Inline overrides for each mode's active scheme, ready to apply. */
export const coloursStorageKey = (theme: Theme) => `theme-colours-${theme}`;
const darkQuery = '(prefers-color-scheme: dark)';

/** Built-in browser chrome colours; they match `--bg` in app.css. */
export const themeColours: Record<Theme, string> = {
  light: builtInSchemes.light.colours.bg,
  dark: builtInSchemes.dark.colours.bg,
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

function read(key: string): string | null {
  try {
    return globalThis.localStorage?.getItem(key) ?? null;
  } catch {
    return null;
  }
}

// Read saved choices on import: pages mount before the layout's onMount.
let current: ThemePreference = parseThemePreference(read(themeStorageKey));
let shown: Theme =
  globalThis.document?.documentElement.dataset.theme === 'dark'
    ? 'dark'
    : 'light';
let schemes: SchemeState = parseSchemeState(read(schemeStorageKey));

export const themePreference = writable<ThemePreference>(current);
export const activeTheme = writable<Theme>(shown);
export const colourSchemes = writable<SchemeState>(schemes);

function write(key: string, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    /* storage unavailable: the choice lasts for this page only */
  }
}

function apply(theme: Theme) {
  shown = theme;
  const root = document.documentElement;
  root.dataset.theme = theme;
  for (const token of colourTokens) root.style.removeProperty(`--${token}`);
  const scheme = activeScheme(schemes, theme);
  for (const [name, value] of Object.entries(schemeOverrides(scheme)))
    root.style.setProperty(name, value);
  document
    .querySelector('meta[name="theme-color"]')
    ?.setAttribute('content', scheme.colours.bg);
  activeTheme.set(theme);
}

const systemDark = () => matchMedia(darkQuery).matches;

/** Load the saved choices and follow OS changes while the mode is `system`. */
export function startTheme(): () => void {
  current = parseThemePreference(read(themeStorageKey));
  themePreference.set(current);
  schemes = parseSchemeState(read(schemeStorageKey));
  colourSchemes.set(schemes);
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
  write(themeStorageKey, preference === 'system' ? null : preference);
  apply(resolveTheme(preference, systemDark()));
}

/** Save custom schemes and mode selections, then repaint. */
export function setColourSchemes(state: SchemeState) {
  schemes = state;
  colourSchemes.set(state);
  write(schemeStorageKey, JSON.stringify(state));
  for (const theme of ['light', 'dark'] as const) {
    const overrides = schemeOverrides(activeScheme(state, theme));
    write(
      coloursStorageKey(theme),
      Object.keys(overrides).length ? JSON.stringify(overrides) : null,
    );
  }
  apply(shown);
}
