import { describe, expect, it } from 'vitest';
import { emptyHistory, historyKey, record, redo, undo } from './edit-history';
import editor from './ColourSchemes.svelte?raw';

describe('edit history', () => {
  it('undoes and redoes back through recorded values', () => {
    let history = record(record(emptyHistory<string>(), 'a'), 'b');
    let current = 'c';
    const back = undo(history, current)!;
    expect(back.value).toBe('b');
    ({ history, value: current } = back);
    ({ history, value: current } = undo(history, current)!);
    expect(current).toBe('a');
    expect(undo(history, current)).toBeNull();
    ({ history, value: current } = redo(history, current)!);
    ({ history, value: current } = redo(history, current)!);
    expect(current).toBe('c');
    expect(redo(history, current)).toBeNull();
  });

  it('drops redo steps once a new change is made', () => {
    const undone = undo(record(emptyHistory<string>(), 'a'), 'b')!;
    expect(undone.history.future).toEqual(['b']);
    expect(record(undone.history, 'a').future).toEqual([]);
  });

  it('keeps a bounded number of steps', () => {
    let history = emptyHistory<number>();
    for (let n = 0; n < 5; n += 1) history = record(history, n, 3);
    expect(history.past).toEqual([2, 3, 4]);
  });
});

describe('history keys', () => {
  const key = (key: string, mods: Partial<KeyboardEvent> = {}) =>
    historyKey({
      key,
      metaKey: false,
      ctrlKey: false,
      shiftKey: false,
      altKey: false,
      ...mods,
    });

  it('maps Cmd/Ctrl+Z to undo and Cmd/Ctrl+Shift+Z or Ctrl+Y to redo', () => {
    expect(key('z', { metaKey: true })).toBe('undo');
    expect(key('z', { ctrlKey: true })).toBe('undo');
    expect(key('Z', { metaKey: true, shiftKey: true })).toBe('redo');
    expect(key('z', { ctrlKey: true, shiftKey: true })).toBe('redo');
    expect(key('y', { ctrlKey: true })).toBe('redo');
  });

  it('ignores plain keys and other modifier combinations', () => {
    expect(key('z')).toBeNull();
    expect(key('z', { metaKey: true, altKey: true })).toBeNull();
    expect(key('y', { metaKey: true })).toBeNull();
    expect(key('x', { metaKey: true })).toBeNull();
  });
});

it('leaves the browser undo to text fields other than hex codes', () => {
  expect(editor).toContain('<svelte:window onkeydown={historyShortcut} />');
  expect(editor).toContain(
    'input:not([type="color"]):not([data-colour-history])',
  );
  expect(editor).toMatch(/class="hex-input"[\s\S]*?data-colour-history/);
});
