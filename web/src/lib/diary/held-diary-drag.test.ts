import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { armDiaryDrag, beginHeldDiaryDrag } from './held-diary-drag';
import { holdToSelect, selectionHoldMs } from './hold-to-select';

class TestMouseEvent extends Event {
  button: number;
  clientX: number;
  clientY: number;
  constructor(type: string, init: MouseEventInit = {}) {
    super(type, init);
    this.button = init.button ?? 0;
    this.clientX = init.clientX ?? 0;
    this.clientY = init.clientY ?? 0;
  }
}
class Row extends EventTarget {
  closest = () => null;
  endpoint = new EventTarget();
  querySelector = vi.fn((): EventTarget | null => this.endpoint);
}
function pointer(type: string, values: Record<string, unknown> = {}) {
  return Object.assign(new Event(type, { cancelable: true }), {
    pointerType: 'touch',
    pointerId: 1,
    isPrimary: true,
    clientX: 25,
    clientY: 80,
    ...values,
  });
}
function touchMove(x: number, y: number) {
  const event = Object.assign(new Event('touchmove', { cancelable: true }), {
    touches: [{ clientX: x, clientY: y }],
  });
  window.dispatchEvent(event);
  return event;
}
function setup() {
  const row = new Row();
  const onCancel = vi.fn();
  const onRelease = vi.fn();
  const callbacks = { onCancel, onRelease };
  const down = vi.fn();
  row.endpoint.addEventListener('mousedown', down);
  const hold = { x: 25, y: 80, isActive: vi.fn(() => true) };
  const start = () =>
    beginHeldDiaryDrag(row as unknown as HTMLElement, hold, callbacks);
  const begin = () => {
    const gesture = start();
    gesture?.arm();
    return gesture;
  };
  return { row, hold, callbacks, onCancel, onRelease, down, start, begin };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('window', new EventTarget());
  vi.stubGlobal('MouseEvent', TestMouseEvent);
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('held diary drag handoff', () => {
  it('arms the invisible endpoint at the original touch coordinates without another hold', () => {
    const { row, down, begin } = setup();
    begin();
    expect(row.querySelector).toHaveBeenCalledWith('.diary-drag-start');
    expect(down).toHaveBeenCalledTimes(1);
    expect(down.mock.calls[0][0]).toMatchObject({
      type: 'mousedown',
      clientX: 25,
      clientY: 80,
      button: 0,
      bubbles: true,
      cancelable: true,
    });
    expect(vi.getTimerCount()).toBe(0);
  });

  it('selects and hands off one uninterrupted hold, forwarding movement without another delay', async () => {
    const { row, down, callbacks, onCancel, onRelease } = setup();
    const select = vi.fn();
    const move = vi.fn();
    const drop = vi.fn();
    row.endpoint.addEventListener('mousedown', () => {
      window.addEventListener('mousemove', move);
      window.addEventListener('touchend', drop);
    });
    const action = holdToSelect(row as unknown as HTMLElement, async (hold) => {
      const gesture = beginHeldDiaryDrag(
        row as unknown as HTMLElement,
        hold,
        callbacks,
      );
      select();
      await Promise.resolve(); // The selection render/tick.
      gesture?.arm();
    });
    row.dispatchEvent(pointer('pointerdown'));
    await vi.advanceTimersByTimeAsync(selectionHoldMs);
    expect(select).toHaveBeenCalledTimes(1);
    expect(down).toHaveBeenCalledTimes(1);
    expect(onRelease).not.toHaveBeenCalled();
    const nativeMove = touchMove(25, 130);
    expect(move).toHaveBeenCalledTimes(1);
    expect(move.mock.calls[0][0]).toMatchObject({
      type: 'mousemove',
      clientX: 25,
      clientY: 130,
    });
    expect(nativeMove.defaultPrevented).toBe(true);
    row.dispatchEvent(pointer('pointerup'));
    window.dispatchEvent(new Event('touchend'));
    window.dispatchEvent(nativeMove);
    expect(move).toHaveBeenCalledTimes(1);
    expect(drop).toHaveBeenCalledTimes(1);
    expect(onRelease).toHaveBeenCalledExactlyOnceWith(true);
    expect(onCancel).not.toHaveBeenCalled();
    action.destroy();
  });

  it('reveals actions only on stationary release, without movement or a replayed release', () => {
    const { begin, onRelease, onCancel } = setup();
    const move = vi.fn();
    const mouseRelease = vi.fn();
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', mouseRelease);
    begin();
    expect(onRelease).not.toHaveBeenCalled();
    window.dispatchEvent(new Event('touchend'));
    expect(onRelease).toHaveBeenCalledExactlyOnceWith(false);
    expect(move).not.toHaveBeenCalled();
    expect(mouseRelease).not.toHaveBeenCalled();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it.each([
    [25, 79],
    [26, 80],
    [25, 20],
    [90, 80],
  ])(
    'remembers ANY movement to (%s, %s), even when returning to the original position',
    (x, y) => {
      const { begin, onRelease } = setup();
      begin();
      touchMove(x, y);
      touchMove(25, 80);
      expect(onRelease).not.toHaveBeenCalled();
      window.dispatchEvent(new Event('touchend'));
      expect(onRelease).toHaveBeenCalledExactlyOnceWith(true);
    },
  );

  it('does not count a touchmove with unchanged coordinates as movement', () => {
    const { begin, onRelease } = setup();
    begin();
    touchMove(25, 80);
    window.dispatchEvent(new Event('touchend'));
    expect(onRelease).toHaveBeenCalledExactlyOnceWith(false);
  });

  it('remembers movement during selection rendering, before the drag endpoint is ready', () => {
    const { start, down, onRelease } = setup();
    const gesture = start();
    touchMove(25, 40);
    touchMove(25, 80);
    window.dispatchEvent(new Event('touchend'));
    gesture?.arm();
    expect(down).not.toHaveBeenCalled();
    expect(onRelease).toHaveBeenCalledExactlyOnceWith(true);
  });

  it('hands off movement that happened while selection was rendering', () => {
    const { start, down } = setup();
    const move = vi.fn();
    window.addEventListener('mousemove', move);
    const gesture = start();
    touchMove(25, 40);
    expect(move).not.toHaveBeenCalled();
    gesture?.arm();
    expect(down).toHaveBeenCalledTimes(1);
    expect(move).toHaveBeenCalledTimes(1);
    expect(move.mock.calls[0][0]).toMatchObject({ clientX: 25, clientY: 40 });
  });

  it.each(['pointerup', 'pointercancel', 'destroy'])(
    'does not arm a stale hold after %s while selection is rendering',
    async (end) => {
      const { row, down, callbacks, onRelease } = setup();
      let finishSelection!: () => void;
      const selection = new Promise<void>((resolve) => {
        finishSelection = resolve;
      });
      const select = vi.fn();
      const action = holdToSelect(
        row as unknown as HTMLElement,
        async (hold) => {
          const gesture = beginHeldDiaryDrag(
            row as unknown as HTMLElement,
            hold,
            callbacks,
          );
          select();
          await selection;
          gesture?.arm();
        },
      );
      row.dispatchEvent(pointer('pointerdown'));
      vi.advanceTimersByTime(selectionHoldMs);
      if (end === 'destroy') action.destroy();
      else row.dispatchEvent(pointer(end));
      window.dispatchEvent(
        new Event(end === 'pointerup' ? 'touchend' : 'touchcancel'),
      );
      finishSelection();
      await selection;
      expect(select).toHaveBeenCalledTimes(1);
      expect(down).not.toHaveBeenCalled();
      if (end === 'pointerup')
        expect(onRelease).toHaveBeenCalledExactlyOnceWith(false);
      else expect(onRelease).not.toHaveBeenCalled();
      action.destroy();
    },
  );

  it('keeps ordinary taps and swipes from arming the endpoint', async () => {
    const { row, down, callbacks } = setup();
    const action = holdToSelect(row as unknown as HTMLElement, (hold) => {
      beginHeldDiaryDrag(row as unknown as HTMLElement, hold, callbacks)?.arm();
    });
    row.dispatchEvent(pointer('pointerdown'));
    row.dispatchEvent(pointer('pointerup'));
    row.dispatchEvent(pointer('pointerdown'));
    row.dispatchEvent(pointer('pointermove', { clientY: 120 }));
    await vi.advanceTimersByTimeAsync(selectionHoldMs);
    expect(down).not.toHaveBeenCalled();
    action.destroy();
  });

  it('ignores inactive holds and rows without an enabled endpoint', () => {
    const { row, hold, down, begin } = setup();
    hold.isActive.mockReturnValue(false);
    begin();
    expect(row.querySelector).not.toHaveBeenCalled();
    hold.isActive.mockReturnValue(true);
    row.querySelector.mockReturnValue(null);
    begin();
    expect(down).not.toHaveBeenCalled();
  });

  it('marks a canceled gesture before releasing the drag zone and cleans listeners', () => {
    const { onCancel, onRelease, begin } = setup();
    const release = vi.fn(() => expect(onCancel).toHaveBeenCalledTimes(1));
    window.addEventListener('mouseup', release);
    begin();
    window.dispatchEvent(new Event('touchcancel'));
    window.dispatchEvent(new Event('touchcancel'));
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(release).toHaveBeenCalledTimes(1);
    expect(onRelease).not.toHaveBeenCalled();
  });

  it('cancels a drag if another finger is added', () => {
    const { onCancel, onRelease, begin } = setup();
    begin();
    window.dispatchEvent(
      Object.assign(new Event('touchstart'), { touches: [{}, {}] }),
    );
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onRelease).not.toHaveBeenCalled();
  });

  it('cancels before selection renders without opening actions or releasing an unrelated drag', () => {
    const { start, down, onCancel, onRelease } = setup();
    const mouseRelease = vi.fn();
    window.addEventListener('mouseup', mouseRelease);
    const gesture = start();
    window.dispatchEvent(new Event('touchcancel'));
    gesture?.arm();
    window.dispatchEvent(new Event('touchend'));
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onRelease).not.toHaveBeenCalled();
    expect(mouseRelease).not.toHaveBeenCalled();
    expect(down).not.toHaveBeenCalled();
  });

  it('tracks a stationary hour-header hold without arming a food drag', () => {
    const { start, down, onRelease } = setup();
    start();
    expect(onRelease).not.toHaveBeenCalled();
    window.dispatchEvent(new Event('touchend'));
    expect(onRelease).toHaveBeenCalledExactlyOnceWith(false);
    expect(down).not.toHaveBeenCalled();
  });

  it('can start a selected row mouse drag without a visible grip', () => {
    const { row, down } = setup();
    expect(armDiaryDrag(row as unknown as HTMLElement, { x: 90, y: 120 })).toBe(
      true,
    );
    expect(down.mock.calls[0][0]).toMatchObject({ clientX: 90, clientY: 120 });
  });

  it('removes tracking listeners on release and does not arm twice', () => {
    const { down, onCancel, onRelease, begin } = setup();
    const gesture = begin();
    gesture?.arm();
    expect(down).toHaveBeenCalledTimes(1);
    window.dispatchEvent(new Event('touchend'));
    window.dispatchEvent(new Event('touchend'));
    window.dispatchEvent(new Event('touchcancel'));
    window.dispatchEvent(
      Object.assign(new Event('touchstart'), { touches: [{}, {}] }),
    );
    expect(onRelease).toHaveBeenCalledExactlyOnceWith(false);
    expect(onCancel).not.toHaveBeenCalled();
  });
});
