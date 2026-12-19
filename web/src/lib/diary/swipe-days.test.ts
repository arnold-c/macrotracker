import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { swipeDays } from './swipe-days';
import { holdToSelect, selectionHoldMs } from './hold-to-select';

class Surface extends EventTarget {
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
function setup(enabled = true) {
  const surface = new Surface();
  const navigate = vi.fn();
  const action = swipeDays(surface as unknown as HTMLElement, {
    navigate,
    enabled,
  });
  const send = (type: string, values: Record<string, unknown> = {}) => {
    const event = pointer(type, values);
    surface.dispatchEvent(event);
    return event;
  };
  return { surface, navigate, action, send };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('window', new EventTarget());
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('diary day swipes', () => {
  it.each([
    [80, -1],
    [-80, 1],
  ])('maps a %s px swipe to day offset %s', (x, direction) => {
    const { send, navigate } = setup();
    send('pointerdown');
    const move = send('pointermove', { clientX: x, clientY: 10 });
    send('pointerup', { clientX: x, clientY: 10 });
    expect(navigate).toHaveBeenCalledExactlyOnceWith(direction);
    expect(move.defaultPrevented).toBe(false);
  });

  it.each([0, 5, 59])('ignores taps and short %s px gestures', (x) => {
    const { send, navigate } = setup();
    send('pointerdown');
    send('pointerup', { clientX: x });
    expect(navigate).not.toHaveBeenCalled();
  });

  it.each([
    [0, 100],
    [70, 60],
    [80, 100],
  ])('ignores vertical and diagonal movement (%s, %s)', (x, y) => {
    const { send, navigate } = setup();
    send('pointerdown');
    send('pointermove', { clientX: x, clientY: y });
    send('pointerup', { clientX: x, clientY: y });
    expect(navigate).not.toHaveBeenCalled();
  });

  it('does not turn an initial vertical scroll into navigation', () => {
    const { send, navigate } = setup();
    send('pointerdown');
    send('pointermove', { clientY: 20 });
    send('pointerup', { clientX: 100 });
    expect(navigate).not.toHaveBeenCalled();
  });

  it('leaves stationary long presses to selection, even if followed by a swipe', () => {
    const { surface, send, navigate } = setup();
    const select = vi.fn();
    const hold = holdToSelect(surface as unknown as HTMLElement, select);
    send('pointerdown');
    vi.advanceTimersByTime(selectionHoldMs);
    send('pointermove', { clientX: 80 });
    send('pointerup', { clientX: 80 });
    expect(select).toHaveBeenCalledTimes(1);
    expect(navigate).not.toHaveBeenCalled();
    hold.destroy();
  });

  it('cancels food selection on a swipe and suppresses the subsequent click', () => {
    const { surface, send, navigate } = setup();
    const select = vi.fn();
    const hold = holdToSelect(surface as unknown as HTMLElement, select);
    send('pointerdown');
    send('pointermove', { clientX: -80 });
    vi.advanceTimersByTime(selectionHoldMs);
    send('pointerup', { clientX: -80 });
    const click = Object.assign(new Event('click', { cancelable: true }), {
      detail: 1,
    });
    surface.dispatchEvent(click);
    expect(navigate).toHaveBeenCalledExactlyOnceWith(1);
    expect(select).not.toHaveBeenCalled();
    expect(click.defaultPrevented).toBe(true);
    const mouse = Object.assign(new Event('click', { cancelable: true }), {
      detail: 1,
      pointerType: 'mouse',
    });
    surface.dispatchEvent(mouse);
    expect(mouse.defaultPrevented).toBe(false);
    const keyboard = Object.assign(new Event('click', { cancelable: true }), {
      detail: 0,
    });
    surface.dispatchEvent(keyboard);
    expect(keyboard.defaultPrevented).toBe(false);
    hold.destroy();
  });

  it('allows a slow swipe if movement starts before the selection hold', () => {
    const { send, navigate } = setup();
    send('pointerdown');
    send('pointermove', { clientX: 15 });
    vi.advanceTimersByTime(1000);
    send('pointerup', { clientX: 80 });
    expect(navigate).toHaveBeenCalledExactlyOnceWith(-1);
  });

  it.each(['mouse', 'pen'])('ignores %s drags', (pointerType) => {
    const { send, navigate } = setup();
    send('pointerdown', { pointerType });
    send('pointerup', { pointerType, clientX: 100 });
    expect(navigate).not.toHaveBeenCalled();
  });

  it('ignores gestures starting on controls, editors and drag grips', () => {
    const { surface, send, navigate } = setup();
    surface.closest.mockReturnValue({});
    send('pointerdown');
    send('pointerup', { clientX: 100 });
    expect(navigate).not.toHaveBeenCalled();
    expect(surface.closest).toHaveBeenCalledWith(
      'input, textarea, select, form, a, button:not(.entry-name):not(.hour-select), .diary-drag-start, [contenteditable]',
    );
  });

  it('leaves directions claimed by row gestures to them', () => {
    const surface = new Surface();
    const navigate = vi.fn();
    const claimed = vi.fn((direction: number) => direction === 1);
    swipeDays(surface as unknown as HTMLElement, {
      navigate,
      enabled: true,
      claimed,
    });
    for (const x of [-100, 100]) {
      surface.dispatchEvent(pointer('pointerdown'));
      surface.dispatchEvent(pointer('pointerup', { clientX: x }));
    }
    expect(navigate).toHaveBeenCalledExactlyOnceWith(-1);
    expect(claimed).toHaveBeenCalledWith(1, surface);
  });

  it('does not block a separate control tap after a swipe', () => {
    const { surface, send } = setup();
    send('pointerdown');
    send('pointerup', { clientX: 100 });
    surface.closest.mockReturnValue({});
    const controlTap = Object.assign(new Event('click', { cancelable: true }), {
      detail: 1,
    });
    surface.dispatchEvent(controlTap);
    expect(controlTap.defaultPrevented).toBe(false);
  });

  it('cancels when the browser claims scrolling or a second finger arrives', () => {
    const { send, navigate } = setup();
    send('pointerdown');
    send('pointercancel', { clientX: 100 });
    send('pointerdown');
    send('pointerdown', { pointerId: 2, isPrimary: false });
    send('pointerup', { clientX: 100 });
    expect(navigate).not.toHaveBeenCalled();
  });

  it('supports disabling navigation during transfers and updating callbacks', () => {
    const { send, navigate, action } = setup(false);
    send('pointerdown');
    send('pointerup', { clientX: 100 });
    expect(navigate).not.toHaveBeenCalled();
    const updated = vi.fn();
    action.update({ enabled: true, navigate: updated });
    send('pointerdown');
    send('pointermove', { clientX: 100 });
    action.update({ enabled: false, navigate: updated });
    send('pointerup', { clientX: 100 });
    expect(updated).not.toHaveBeenCalled();
    action.update({ enabled: true, navigate: updated });
    send('pointerdown');
    send('pointerup', { clientX: -100 });
    expect(updated).toHaveBeenCalledExactlyOnceWith(1);
  });

  it('removes gesture and click listeners when destroyed', () => {
    const { send, surface, navigate, action } = setup();
    send('pointerdown');
    action.destroy();
    send('pointerup', { clientX: 100 });
    send('pointerdown');
    send('pointerup', { clientX: 100 });
    const click = Object.assign(new Event('click', { cancelable: true }), {
      detail: 1,
    });
    surface.dispatchEvent(click);
    expect(navigate).not.toHaveBeenCalled();
    expect(click.defaultPrevented).toBe(false);
  });
});
