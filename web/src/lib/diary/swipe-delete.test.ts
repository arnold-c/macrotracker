import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { holdToSelect, selectionHoldMs } from './hold-to-select';
import {
  deleteDistance,
  revealWidth,
  swipeDeleteClaims,
  swipeDeleteRows,
  swipeDeleteIds,
  swipeRelease,
} from './swipe-delete';

class Row extends EventTarget {
  offsetWidth = 300;
  dataset: Record<string, string> = {};
  attributes = new Set<string>();
  properties = new Map<string, string>();
  style = {
    setProperty: (name: string, value: string) =>
      this.properties.set(name, value),
    removeProperty: (name: string) => this.properties.delete(name),
  };
  closest = vi.fn((): object | null => null);
  contains = (target: unknown) => target === this || target === this.button;
  button = Object.assign(new EventTarget(), {
    closest: (selector: string) =>
      selector === '[data-swipe-confirm]' ? this.button : null,
  });
  toggleAttribute(name: string, force: boolean) {
    if (force) this.attributes.add(name);
    else this.attributes.delete(name);
  }
  removeAttribute(name: string) {
    this.attributes.delete(name);
  }
  get offset() {
    return this.properties.get('--swipe-x');
  }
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
function click(target: EventTarget, row: Row) {
  const event = Object.assign(new Event('click', { cancelable: true }), {
    detail: 1,
  });
  Object.defineProperty(event, 'target', { value: target });
  row.dispatchEvent(event);
  return event;
}
const sender =
  (row: Row) =>
  (type: string, values: Record<string, unknown> = {}) =>
    row.dispatchEvent(pointer(type, values));
function setup(enabled = true, peers: Row[] = []) {
  const swipeDelete = swipeDeleteRows();
  const row = new Row();
  const remove = vi.fn();
  const action = swipeDelete(row as unknown as HTMLElement, {
    enabled,
    group: () => peers as unknown as HTMLElement[],
    remove,
  });
  const send = sender(row);
  const swipe = (x: number, values: Record<string, unknown> = {}) => {
    send('pointerdown', values);
    send('pointermove', { clientX: x / 2, ...values });
    send('pointerup', { clientX: x, ...values });
  };
  return { swipeDelete, row, remove, action, send, swipe };
}
/** A selected row and two selected peers, each with its own action. */
function selection() {
  const peers = [new Row(), new Row()];
  const rows = setup(true, peers);
  const peerRemove = vi.fn();
  for (const peer of peers)
    rows.swipeDelete(peer as unknown as HTMLElement, {
      enabled: true,
      group: () => [rows.row, ...peers] as unknown as HTMLElement[],
      remove: peerRemove,
    });
  return { ...rows, peers, peerRemove };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('window', new EventTarget());
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('swipe delete rules', () => {
  it('deletes the whole selection from a selected row', () => {
    expect(swipeDeleteIds('b', ['a', 'b', 'c'])).toEqual(['a', 'b', 'c']);
  });

  it('deletes only an unselected row, leaving the selection', () => {
    expect(swipeDeleteIds('d', ['a', 'b'])).toEqual(['d']);
    expect(swipeDeleteIds('d', [])).toEqual(['d']);
  });

  it('deep swipes need 60% of the row, but at least 160 px', () => {
    expect(deleteDistance(400)).toBe(240);
    expect(deleteDistance(200)).toBe(160);
  });

  it.each([
    [39, 'close'],
    [40, 'open'],
    [179, 'open'],
    [180, 'delete'],
  ] as const)(
    'releasing %s px on a 300 px row will %s',
    (distance, release) => {
      expect(swipeRelease(distance, 300)).toBe(release);
    },
  );
});

describe('diary swipe to delete', () => {
  it('deletes at once on a deep right-to-left swipe', async () => {
    const { swipe, remove, row } = setup();
    swipe(-200);
    expect(remove).toHaveBeenCalledOnce();
    expect(row.offset).toBe('-300px');
    await vi.runAllTimersAsync();
    expect(row.dataset.swipe).toBeUndefined();
    expect(row.properties.has('--swipe-x')).toBe(false);
  });

  it('opens a Delete button on a short swipe, which deletes when tapped', () => {
    const { swipe, remove, row } = setup();
    swipe(-60);
    expect(remove).not.toHaveBeenCalled();
    expect(row.dataset.swipe).toBe('open');
    expect(row.offset).toBe(`-${revealWidth}px`);
    const confirm = click(row.button, row);
    expect(confirm.defaultPrevented).toBe(true);
    expect(remove).toHaveBeenCalledOnce();
  });

  it('closes an open row on a tap, without opening its editor', () => {
    const { swipe, send, remove, row } = setup();
    swipe(-60);
    send('pointerdown');
    send('pointerup');
    expect(row.dataset.swipe).toBe('settle');
    expect(click(row, row).defaultPrevented).toBe(true);
    vi.advanceTimersByTime(1000);
    expect(click(row, row).defaultPrevented).toBe(false);
    expect(click(row.button, row).defaultPrevented).toBe(true);
    expect(remove).not.toHaveBeenCalled();
  });

  it('closes an open row on a tap elsewhere', () => {
    const { swipe, row } = setup();
    swipe(-60);
    const inside = new Event('pointerdown');
    Object.defineProperty(inside, 'target', { value: row.button });
    window.dispatchEvent(inside);
    expect(row.dataset.swipe).toBe('open');
    window.dispatchEvent(new Event('pointerdown'));
    expect(row.dataset.swipe).toBe('settle');
  });

  it('closes an open row swiped back to the right, or deepens it', () => {
    const { send, swipe, remove, row } = setup();
    swipe(-60);
    send('pointerdown');
    send('pointermove', { clientX: 40 });
    expect(row.offset).toBe(`-${revealWidth - 40}px`);
    send('pointerup', { clientX: 80 });
    expect(row.dataset.swipe).toBe('settle');
    swipe(-60);
    swipe(-100);
    expect(remove).toHaveBeenCalledOnce();
  });

  it('follows the finger and arms past the deep threshold', () => {
    const { send, row, remove } = setup();
    send('pointerdown');
    send('pointermove', { clientX: -50 });
    expect(row.dataset.swipe).toBe('drag');
    expect(row.offset).toBe('-50px');
    expect(row.attributes.has('data-swipe-armed')).toBe(false);
    send('pointermove', { clientX: -185 });
    expect(row.attributes.has('data-swipe-armed')).toBe(true);
    send('pointermove', { clientX: -400 });
    expect(row.offset).toBe('-300px');
    send('pointermove', { clientX: 20 });
    expect(row.offset).toBe('0px');
    send('pointerup', { clientX: 20 });
    expect(remove).not.toHaveBeenCalled();
    expect(row.dataset.swipe).toBe('settle');
  });

  it('settles back when released short of opening', () => {
    const { swipe, remove, row } = setup();
    swipe(-30);
    expect(remove).not.toHaveBeenCalled();
    expect(row.offset).toBe('0px');
    vi.advanceTimersByTime(250);
    expect(row.dataset.swipe).toBeUndefined();
  });

  it('leaves left-to-right swipes on closed rows to day navigation', () => {
    const { swipe, remove, row } = setup();
    swipe(200);
    expect(remove).not.toHaveBeenCalled();
    expect(row.dataset.swipe).toBeUndefined();
  });

  it.each([
    [0, 200],
    [-130, 140],
  ])('leaves vertical scrolls (%s, %s) to the page', (x, y) => {
    const { send, remove, row } = setup();
    send('pointerdown');
    send('pointermove', { clientX: x / 2, clientY: y / 2 });
    send('pointerup', { clientX: x, clientY: y });
    expect(remove).not.toHaveBeenCalled();
    expect(row.dataset.swipe).toBeUndefined();
  });

  it('leaves stationary holds to selection, even if followed by a swipe', () => {
    const { row, send, remove } = setup();
    const select = vi.fn();
    const hold = holdToSelect(row as unknown as HTMLElement, select);
    send('pointerdown');
    vi.advanceTimersByTime(selectionHoldMs);
    send('pointermove', { clientX: -200 });
    send('pointerup', { clientX: -200 });
    expect(select).toHaveBeenCalledOnce();
    expect(remove).not.toHaveBeenCalled();
    hold.destroy();
  });

  it.each(['mouse', 'pen'])('ignores %s drags (desktop)', (pointerType) => {
    const { swipe, remove, row } = setup();
    swipe(-200, { pointerType });
    expect(remove).not.toHaveBeenCalled();
    expect(row.dataset.swipe).toBeUndefined();
  });

  it('ignores gestures starting on controls and editors', () => {
    const { row, swipe, remove } = setup();
    row.closest.mockReturnValue({});
    swipe(-200);
    expect(remove).not.toHaveBeenCalled();
  });

  it('settles without deleting when canceled or a second finger arrives', () => {
    const { send, remove, row } = setup();
    send('pointerdown');
    send('pointermove', { clientX: -200 });
    send('pointercancel', { clientX: -200 });
    send('pointerdown');
    send('pointermove', { clientX: -200 });
    send('pointerdown', { pointerId: 2, isPrimary: false });
    send('pointerup', { clientX: -200 });
    expect(remove).not.toHaveBeenCalled();
    expect(row.offset).toBe('0px');
  });

  it('closes and stops when disabled (desktop layout, transfers)', () => {
    const { swipe, send, remove, action, row } = setup(false);
    swipe(-200);
    expect(remove).not.toHaveBeenCalled();
    const updated = vi.fn();
    const options = (enabled: boolean) => ({
      enabled,
      group: () => [],
      remove: updated,
    });
    action.update(options(true));
    swipe(-60);
    action.update(options(false));
    expect(row.dataset.swipe).toBe('settle');
    action.update(options(true));
    send('pointerdown');
    send('pointermove', { clientX: -200 });
    action.update(options(false));
    expect(row.offset).toBe('0px');
    send('pointerup', { clientX: -200 });
    expect(updated).not.toHaveBeenCalled();
  });

  it('settles back once a delete resolves or fails', async () => {
    const row = new Row();
    swipeDeleteRows()(row as unknown as HTMLElement, {
      enabled: true,
      group: () => [],
      remove: () => Promise.reject(new Error('offline')),
    });
    row.dispatchEvent(pointer('pointerdown'));
    row.dispatchEvent(pointer('pointermove', { clientX: -200 }));
    row.dispatchEvent(pointer('pointerup', { clientX: -200 }));
    expect(row.offset).toBe('-300px');
    await vi.advanceTimersByTimeAsync(0);
    expect(row.offset).toBe('0px');
  });

  it('closes and removes its listeners when destroyed', () => {
    const { swipe, remove, action, row } = setup();
    swipe(-60);
    action.destroy();
    expect(row.dataset.swipe).toBe('settle');
    swipe(-200);
    expect(click(row.button, row).defaultPrevented).toBe(false);
    expect(remove).not.toHaveBeenCalled();
  });
});

describe('page swipes claimed by rows', () => {
  /** A start element inside `row`, found by its enabled marker. */
  const startIn = (row: Row | null) =>
    ({
      closest: (selector: string) =>
        selector === '[data-swipe-delete]' &&
        row?.attributes.has('data-swipe-delete')
          ? {
              hasAttribute: (name: string) =>
                name === 'data-swipe' && 'swipe' in row.dataset,
            }
          : null,
    }) as unknown as Element;

  it('claims leftward swipes on enabled rows, leaving rightward ones', () => {
    const { row } = setup();
    expect(swipeDeleteClaims(1, startIn(row))).toBe(true);
    expect(swipeDeleteClaims(-1, startIn(row))).toBe(false);
    expect(swipeDeleteClaims(1, startIn(null))).toBe(false);
  });

  it('claims both directions on an open row', () => {
    const { row, swipe } = setup();
    swipe(-60);
    expect(swipeDeleteClaims(-1, startIn(row))).toBe(true);
  });

  it('claims nothing on disabled or destroyed rows', () => {
    const { row, action } = setup(false);
    expect(swipeDeleteClaims(1, startIn(row))).toBe(false);
    const options = { enabled: true, group: () => [], remove: vi.fn() };
    action.update(options);
    expect(swipeDeleteClaims(1, startIn(row))).toBe(true);
    action.destroy();
    expect(swipeDeleteClaims(1, startIn(row))).toBe(false);
  });
});

describe('swiping a selection', () => {
  it('moves, arms and deletes the selected rows together', async () => {
    const { send, row, peers, remove, peerRemove } = selection();
    send('pointerdown');
    send('pointermove', { clientX: -50 });
    for (const each of [row, ...peers]) {
      expect(each.dataset.swipe).toBe('drag');
      expect(each.offset).toBe('-50px');
    }
    send('pointermove', { clientX: -200 });
    expect(peers.every((peer) => peer.attributes.has('data-swipe-armed'))).toBe(
      true,
    );
    send('pointerup', { clientX: -200 });
    expect(peers.map((peer) => peer.offset)).toEqual(['-300px', '-300px']);
    expect(remove).toHaveBeenCalledOnce();
    expect(peerRemove).not.toHaveBeenCalled();
    await vi.runAllTimersAsync();
    expect(peers.map((peer) => peer.dataset.swipe)).toEqual([
      undefined,
      undefined,
    ]);
  });

  it('opens together, and any revealed Delete deletes the selection', () => {
    const { swipe, row, peers, remove, peerRemove } = selection();
    swipe(-60);
    expect([row, ...peers].map((each) => each.dataset.swipe)).toEqual([
      'open',
      'open',
      'open',
    ]);
    const inside = new Event('pointerdown');
    Object.defineProperty(inside, 'target', { value: peers[1].button });
    window.dispatchEvent(inside);
    expect(click(peers[1].button, peers[1]).defaultPrevented).toBe(true);
    expect(remove).toHaveBeenCalledOnce();
    expect(peerRemove).not.toHaveBeenCalled();
    expect(row.offset).toBe('-300px');
  });

  it('closes together on a tap on any selected row, without opening it', () => {
    const { swipe, row, peers } = selection();
    swipe(-60);
    const tap = sender(peers[0]);
    tap('pointerdown');
    tap('pointerup');
    expect([row, ...peers].map((each) => each.offset)).toEqual([
      '0px',
      '0px',
      '0px',
    ]);
    expect(click(peers[0], peers[0]).defaultPrevented).toBe(true);
  });

  it('continues an open selection from whichever row is swiped', () => {
    const { swipe, row, peers, remove } = selection();
    swipe(-60);
    const send = sender(peers[1]);
    send('pointerdown');
    send('pointermove', { clientX: -20 });
    expect([row, ...peers].map((each) => each.offset)).toEqual(
      Array(3).fill(`-${revealWidth + 20}px`),
    );
    send('pointerup', { clientX: 90 });
    expect(row.dataset.swipe).toBe('settle');
    expect(remove).not.toHaveBeenCalled();
  });
});
