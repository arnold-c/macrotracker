import { getContext, setContext } from 'svelte';

const key = Symbol('shortcut-help');

/** Lets page components (e.g. the sidebar) open the keyboard shortcut help. */
export function provideShortcutHelp(open: () => void): void {
  setContext(key, open);
}

export function shortcutHelp(): () => void {
  return getContext<(() => void) | undefined>(key) ?? (() => {});
}
