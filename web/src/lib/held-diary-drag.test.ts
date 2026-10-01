import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { beginHeldDiaryDrag } from './held-diary-drag';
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
  grip = new EventTarget();
  querySelector = vi.fn((): EventTarget | null => this.grip);
}
function pointer(type: string, values: Record<string, unknown> = {}) {
  return Object.assign(new Event(type, { cancelable: true }), {
    pointerType: 'touch', pointerId: 1, isPrimary: true, clientX: 25, clientY: 80, ...values
  });
}
function setup() {
  const row = new Row();
  const onCancel = vi.fn();
  const down = vi.fn();
  row.grip.addEventListener('mousedown', down);
  const hold = { x: 25, y: 80, isActive: vi.fn(() => true) };
  const begin = () => beginHeldDiaryDrag(row as unknown as HTMLElement, hold, onCancel);
  return { row, hold, onCancel, down, begin };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('window', new EventTarget());
  vi.stubGlobal('MouseEvent', TestMouseEvent);
});
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

describe('held diary drag handoff', () => {
  it('arms the existing grip at the original touch coordinates without another hold', () => {
    const { row, down, begin } = setup();
    begin();
    expect(row.querySelector).toHaveBeenCalledWith('.dnd-handle');
    expect(down).toHaveBeenCalledTimes(1);
    expect(down.mock.calls[0][0]).toMatchObject({
      type: 'mousedown', clientX: 25, clientY: 80, button: 0, bubbles: true, cancelable: true
    });
    expect(vi.getTimerCount()).toBe(0);
  });

  it('selects and hands off one uninterrupted hold, forwarding movement without another delay', async () => {
    const { row, down, onCancel } = setup();
    const select = vi.fn();
    const move = vi.fn();
    const drop = vi.fn();
    // The drag zone installs native touch listeners when its grip is armed.
    row.grip.addEventListener('mousedown', () => {
      window.addEventListener('mousemove', move);
      window.addEventListener('touchend', drop);
    });
    const action = holdToSelect(row as unknown as HTMLElement, async (hold) => {
      select();
      await Promise.resolve(); // The selection render/tick.
      beginHeldDiaryDrag(row as unknown as HTMLElement, hold, onCancel);
    });
    row.dispatchEvent(pointer('pointerdown'));
    await vi.advanceTimersByTimeAsync(selectionHoldMs);
    expect(select).toHaveBeenCalledTimes(1);
    expect(down).toHaveBeenCalledTimes(1);
    const nativeMove = Object.assign(new Event('touchmove', { cancelable: true }), {
      touches: [{ clientX: 25, clientY: 130 }]
    });
    window.dispatchEvent(nativeMove);
    expect(move).toHaveBeenCalledTimes(1);
    expect(move.mock.calls[0][0]).toMatchObject({ type: 'mousemove', clientX: 25, clientY: 130 });
    expect(nativeMove.defaultPrevented).toBe(true);
    row.dispatchEvent(pointer('pointerup'));
    window.dispatchEvent(new Event('touchend'));
    window.dispatchEvent(nativeMove);
    expect(move).toHaveBeenCalledTimes(1);
    expect(drop).toHaveBeenCalledTimes(1);
    expect(onCancel).not.toHaveBeenCalled();
    action.destroy();
  });

  it('does not start movement or replay a release when a held finger is lifted in place', () => {
    const { begin, onCancel } = setup();
    const move = vi.fn();
    const mouseRelease = vi.fn();
    window.addEventListener('mousemove', move);
    window.addEventListener('mouseup', mouseRelease);
    begin();
    window.dispatchEvent(new Event('touchend'));
    expect(move).not.toHaveBeenCalled();
    expect(mouseRelease).not.toHaveBeenCalled();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it.each(['pointerup', 'pointercancel', 'destroy'])('does not arm a stale hold after %s while selection is rendering', async (end) => {
    const { row, down, onCancel } = setup();
    let finishSelection!: () => void;
    const selection = new Promise<void>((resolve) => { finishSelection = resolve; });
    const select = vi.fn();
    const action = holdToSelect(row as unknown as HTMLElement, async (hold) => {
      select();
      await selection;
      beginHeldDiaryDrag(row as unknown as HTMLElement, hold, onCancel);
    });
    row.dispatchEvent(pointer('pointerdown'));
    vi.advanceTimersByTime(selectionHoldMs);
    if (end === 'destroy') action.destroy();
    else row.dispatchEvent(pointer(end));
    finishSelection();
    await selection;
    expect(select).toHaveBeenCalledTimes(1);
    expect(down).not.toHaveBeenCalled();
    action.destroy();
  });

  it('keeps ordinary taps and swipes from arming the grip', async () => {
    const { row, down, onCancel } = setup();
    const action = holdToSelect(row as unknown as HTMLElement, (hold) => {
      beginHeldDiaryDrag(row as unknown as HTMLElement, hold, onCancel);
    });
    row.dispatchEvent(pointer('pointerdown'));
    row.dispatchEvent(pointer('pointerup'));
    row.dispatchEvent(pointer('pointerdown'));
    row.dispatchEvent(pointer('pointermove', { clientY: 120 }));
    await vi.advanceTimersByTimeAsync(selectionHoldMs);
    expect(down).not.toHaveBeenCalled();
    action.destroy();
  });

  it('ignores inactive holds and rows without an enabled grip', () => {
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
    const { onCancel, begin } = setup();
    const release = vi.fn(() => expect(onCancel).toHaveBeenCalledTimes(1));
    window.addEventListener('mouseup', release);
    begin();
    window.dispatchEvent(new Event('touchcancel'));
    window.dispatchEvent(new Event('touchcancel'));
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(release).toHaveBeenCalledTimes(1);
  });

  it('cancels a drag if another finger is added', () => {
    const { onCancel, begin } = setup();
    begin();
    window.dispatchEvent(Object.assign(new Event('touchstart'), { touches: [{}, {}] }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it('removes cancellation listeners on normal release without ending the native drag twice', () => {
    const { onCancel, begin } = setup();
    const release = vi.fn();
    window.addEventListener('mouseup', release);
    begin();
    window.dispatchEvent(new Event('touchend'));
    window.dispatchEvent(new Event('touchcancel'));
    window.dispatchEvent(Object.assign(new Event('touchstart'), { touches: [{}, {}] }));
    expect(onCancel).not.toHaveBeenCalled();
    expect(release).not.toHaveBeenCalled();
  });
});
