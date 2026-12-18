import { writable } from 'svelte/store';
import { api, json } from '../api';
import {
  activeScheme,
  builtInSchemes,
  colourTokens,
  emptySchemeState,
  parseSchemeState,
  schemeOverrides,
  type SchemeState,
} from './colour-schemes';

/** A device-local appearance choice; `system` follows the OS setting.
 * Colour schemes, by contrast, belong to the account and sync between
 * devices; this device keeps a copy so they paint before the app loads. */
export type ThemePreference = 'light' | 'dark' | 'system';
export type Theme = 'light' | 'dark';

// app.html reads these keys before first paint to avoid a flash.
export const themeStorageKey = 'theme';
export const schemeStorageKey = 'colour-schemes';
/** Inline overrides for each mode's active scheme, ready to apply. */
export const coloursStorageKey = (theme: Theme) => `theme-colours-${theme}`;
/** The account whose schemes this device's copy holds. */
export const schemeOwnerKey = 'colour-schemes-owner';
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

/** Keep schemes on this device and repaint, without touching the account. */
function keepLocally(state: SchemeState) {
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
  if (globalThis.document) apply(shown);
}

/** `local`: not yet linked to the account; `error`: the last save failed and
 * is retried with the next change or account check. */
export type SchemeSync = 'local' | 'saving' | 'saved' | 'error';
export const schemeSync = writable<SchemeSync>('local');
let account: string | null = null;
let unsaved = false;
let uploadTimer: ReturnType<typeof setTimeout> | undefined;

async function upload() {
  clearTimeout(uploadTimer);
  if (!account) return;
  const sent = schemes;
  schemeSync.set('saving');
  try {
    await api('/preferences', {
      method: 'PUT',
      ...json({ colour_schemes: sent }),
    });
    if (schemes === sent) {
      unsaved = false;
      schemeSync.set('saved');
    }
  } catch {
    schemeSync.set('error');
  }
}

/** Save custom schemes and mode selections, repaint, and share them with
 * the account shortly after (a picker drag is one upload). */
export function setColourSchemes(state: SchemeState) {
  keepLocally(state);
  unsaved = true;
  clearTimeout(uploadTimer);
  uploadTimer = setTimeout(upload, 600);
}

export type SyncAction =
  'upload-local' | 'adopt-remote' | 'reset-local' | 'keep';

/** How this device's copy meets the account's saved schemes. Unsaved edits
 * win; otherwise the account's copy wins. A copy saved before syncing is
 * adopted by the first account to load, never one from another account. */
export function syncAction({
  remote,
  localOwner,
  owner,
  hasCustom,
  unsaved,
}: {
  remote: unknown;
  localOwner: string | null;
  owner: string;
  hasCustom: boolean;
  unsaved: boolean;
}): SyncAction {
  const mine = localOwner === null || localOwner === owner;
  if (unsaved && mine) return 'upload-local';
  if (remote && typeof remote === 'object') return 'adopt-remote';
  if (!mine) return 'reset-local';
  return hasCustom ? 'upload-local' : 'keep';
}

/** Load the signed-in account's schemes; call again to pick up changes made
 * on other devices. */
export async function syncColourSchemes(owner: string) {
  let remote: unknown;
  try {
    remote = (await api<{ colour_schemes?: unknown }>('/preferences'))
      .colour_schemes;
  } catch {
    schemeSync.set('error');
    return;
  }
  const action = syncAction({
    remote,
    localOwner: read(schemeOwnerKey),
    owner,
    hasCustom: schemes.custom.length > 0,
    unsaved,
  });
  account = owner;
  write(schemeOwnerKey, owner);
  if (action === 'adopt-remote')
    keepLocally(parseSchemeState(JSON.stringify(remote)));
  if (action === 'reset-local') keepLocally(emptySchemeState());
  if (action === 'upload-local') await upload();
  else schemeSync.set('saved');
}
