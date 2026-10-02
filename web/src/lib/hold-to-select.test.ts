import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { holdToSelect, selectionHoldMs } from './hold-to-select';

// The action only needs event listeners and closest(); no browser layout is involved.
class Row extends EventTarget {
  closest = vi.fn((): object | null => null);
}
function pointer(type: string, values: Record<string, unknown> = {}) {
  return Object.assign(new Event(type, { cancelable: true }), {
    pointerType: 'touch',
    pointerId: 1,
    isPrimary: true,
    clientX: 0,
    clientY: 0,
    ...values,
  });
}
function click(values: Record<string, unknown> = {}) {
  return Object.assign(new Event('click', { cancelable: true }), {
    detail: 1,
    ...values,
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('window', new EventTarget());
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});
function setup() {
  const row = new Row();
  const select = vi.fn();
  const action = holdToSelect(row as unknown as HTMLElement, select);
  return { row, select, action };
}

describe('touch diary selection', () => {
  it('selects once after a stationary long press without blocking scrolling', () => {
    const { row, select } = setup();
    const down = pointer('pointerdown');
    row.dispatchEvent(down);
    vi.advanceTimersByTime(selectionHoldMs - 1);
    expect(select).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(select).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(selectionHoldMs);
    expect(select).toHaveBeenCalledTimes(1);
    expect(down.defaultPrevented).toBe(false);
  });

  it('does not select on a tap and lets the row click open the editor', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown'));
    row.dispatchEvent(pointer('pointerup'));
    const tap = click();
    const rowClick = vi.fn();
    row.addEventListener('click', rowClick);
    row.dispatchEvent(tap);
    vi.advanceTimersByTime(selectionHoldMs);
    expect(select).not.toHaveBeenCalled();
    expect(tap.defaultPrevented).toBe(false);
    expect(rowClick).toHaveBeenCalledTimes(1);
  });

  it('does not toggle selection back off via the click following a long press', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown'));
    vi.advanceTimersByTime(selectionHoldMs);
    row.dispatchEvent(pointer('pointerup'));
    const tap = click();
    row.dispatchEvent(tap);
    expect(select).toHaveBeenCalledTimes(1);
    expect(tap.defaultPrevented).toBe(true);
  });

  it('cancels on scrolling movement, even if the finger returns to its origin', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown'));
    const swipe = pointer('pointermove', { clientY: 11 });
    row.dispatchEvent(swipe);
    row.dispatchEvent(pointer('pointermove'));
    vi.advanceTimersByTime(selectionHoldMs);
    expect(select).not.toHaveBeenCalled();
    expect(swipe.defaultPrevented).toBe(false);
    row.dispatchEvent(pointer('pointerup'));
    const afterSwipe = click();
    row.dispatchEvent(afterSwipe);
    expect(afterSwipe.defaultPrevented).toBe(true);
  });

  it('allows small finger movements during the hold', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown'));
    row.dispatchEvent(pointer('pointermove', { clientX: 3, clientY: 4 }));
    vi.advanceTimersByTime(selectionHoldMs);
    expect(select).toHaveBeenCalledTimes(1);
  });

  it.each(['pointerup', 'pointercancel'])(
    'cancels on %s before the hold completes',
    (type) => {
      const { row, select } = setup();
      row.dispatchEvent(pointer('pointerdown'));
      row.dispatchEvent(pointer(type));
      vi.advanceTimersByTime(selectionHoldMs);
      expect(select).not.toHaveBeenCalled();
      const afterGesture = click();
      row.dispatchEvent(afterGesture);
      expect(afterGesture.defaultPrevented).toBe(type === 'pointercancel');
    },
  );

  it('cancels when the page scrolls', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown'));
    window.dispatchEvent(new Event('scroll'));
    vi.advanceTimersByTime(selectionHoldMs);
    expect(select).not.toHaveBeenCalled();
    row.dispatchEvent(pointer('pointerup'));
    const afterScroll = click();
    row.dispatchEvent(afterScroll);
    expect(afterScroll.defaultPrevented).toBe(true);
  });

  it('cancels on a second finger', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown'));
    row.dispatchEvent(
      pointer('pointerdown', { pointerId: 2, isPrimary: false }),
    );
    vi.advanceTimersByTime(selectionHoldMs);
    expect(select).not.toHaveBeenCalled();
  });

  it('leaves checkboxes, buttons, edit forms, drag grips and add menus alone', () => {
    const { row, select } = setup();
    row.closest.mockReturnValue({});
    row.dispatchEvent(pointer('pointerdown'));
    vi.advanceTimersByTime(selectionHoldMs);
    const tap = click();
    row.dispatchEvent(tap);
    expect(select).not.toHaveBeenCalled();
    expect(tap.defaultPrevented).toBe(false);
    expect(row.closest).toHaveBeenCalledWith(
      'input, button:not(.entry-name):not(.hour-select), a, form, label, .diary-drag-start, .add-menu',
    );
  });

  it('suppresses the post-hold tap on hour headers just like food rows', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown'));
    vi.advanceTimersByTime(selectionHoldMs);
    row.dispatchEvent(pointer('pointerup'));
    const tap = click();
    row.dispatchEvent(tap);
    expect(select).toHaveBeenCalledTimes(1);
    expect(tap.defaultPrevented).toBe(true);
    expect(row.closest).toHaveBeenCalledWith(
      'input, button:not(.entry-name):not(.hour-select), a, form, label, .diary-drag-start, .add-menu',
    );
  });

  it('preserves mouse and keyboard clicks, even immediately after a touch gesture', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown', { pointerType: 'mouse' }));
    vi.advanceTimersByTime(selectionHoldMs);
    expect(select).not.toHaveBeenCalled();
    row.dispatchEvent(pointer('pointerdown'));
    row.dispatchEvent(pointer('pointerup'));
    for (const event of [
      click({ pointerType: 'mouse' }),
      click({ detail: 0 }),
    ]) {
      row.dispatchEvent(event);
      expect(event.defaultPrevented).toBe(false);
    }
  });

  it('keeps the original touch active across selection rendering and subsequent movement', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown', { clientX: 30, clientY: 60 }));
    vi.advanceTimersByTime(selectionHoldMs);
    const hold = select.mock.calls[0][0];
    expect(hold).toMatchObject({ x: 30, y: 60 });
    expect(hold.isActive()).toBe(true);
    // Revealing selection actions may scroll the page while the touch is held.
    window.dispatchEvent(new Event('scroll'));
    row.dispatchEvent(pointer('pointermove', { clientX: 30, clientY: 100 }));
    expect(hold.isActive()).toBe(true);
    row.dispatchEvent(pointer('pointerup'));
    expect(hold.isActive()).toBe(false);
  });

  it.each(['pointerup', 'pointercancel', 'second touch', 'destroy'])(
    'invalidates the hold on %s before asynchronous selection finishes',
    (end) => {
      const { row, select, action } = setup();
      row.dispatchEvent(pointer('pointerdown'));
      vi.advanceTimersByTime(selectionHoldMs);
      const hold = select.mock.calls[0][0];
      if (end === 'destroy') action.destroy();
      else if (end === 'second touch')
        row.dispatchEvent(
          pointer('pointerdown', { pointerId: 2, isPrimary: false }),
        );
      else row.dispatchEvent(pointer(end));
      expect(hold.isActive()).toBe(false);
    },
  );

  it('does not let a later touch revive an earlier hold', () => {
    const { row, select } = setup();
    row.dispatchEvent(pointer('pointerdown'));
    vi.advanceTimersByTime(selectionHoldMs);
    const hold = select.mock.calls[0][0];
    row.dispatchEvent(pointer('pointerup'));
    row.dispatchEvent(pointer('pointerdown'));
    expect(hold.isActive()).toBe(false);
  });

  it('uses the updated callback and removes listeners and timers on destroy', () => {
    const { row, select, action } = setup();
    const updated = vi.fn();
    action.update(updated);
    row.dispatchEvent(pointer('pointerdown'));
    vi.advanceTimersByTime(selectionHoldMs);
    expect(updated).toHaveBeenCalledTimes(1);
    expect(select).not.toHaveBeenCalled();
    row.dispatchEvent(pointer('pointerdown'));
    action.destroy();
    vi.advanceTimersByTime(selectionHoldMs);
    row.dispatchEvent(pointer('pointerdown'));
    vi.advanceTimersByTime(selectionHoldMs);
    expect(updated).toHaveBeenCalledTimes(1);
  });
});
