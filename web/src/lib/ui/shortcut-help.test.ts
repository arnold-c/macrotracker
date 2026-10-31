import { expect, it } from 'vitest';
import nav from './NavMenu.svelte?raw';
import layout from '../../routes/+layout.svelte?raw';

it('opens shortcut help from the sidebar instead of hinting under sections', () => {
  expect(nav).not.toContain('ShortcutHint');
  expect(nav).toContain('onclick={showShortcuts}');
  expect(nav).toContain('aria-keyshortcuts="?"');
  expect(layout).toContain('provideShortcutHelp(() => shortcuts.showHelp())');
});
