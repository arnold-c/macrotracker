import { expect, it } from 'vitest';
import { moveSelection } from './command-palette';
import palette from './CommandPalette.svelte?raw';

it('moves the highlighted command with the arrow keys, wrapping around', () => {
  expect(moveSelection('ArrowDown', 0, 3)).toBe(1);
  expect(moveSelection('ArrowDown', 2, 3)).toBe(0);
  expect(moveSelection('ArrowUp', 0, 3)).toBe(2);
  expect(moveSelection('ArrowUp', 0, 0)).toBeNull();
  expect(moveSelection('Enter', 0, 3)).toBeNull();
});

it('runs the highlighted command on Enter and relies on Esc to close', () => {
  expect(palette).toContain('filtered[active]?.run()');
  expect(palette).toContain('aria-activedescendant');
  expect(palette).not.toContain('>Close</button>');
});
