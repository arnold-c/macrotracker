import { selectionHoldMs } from './hold-to-select';
import { interactive } from './swipe-days';

export type SwipeDeleteOptions = {
  enabled: boolean;
  /** Deletes the swiped entries and reports its own failures; the row
   * slides back once it finishes. */
  remove: () => Promise<void> | void;
};
const movementTolerance = 10;
const settleMs = 200;
/** Width of the Delete button a short swipe leaves open. */
export const revealWidth = 96;
/** Release distance that opens the Delete button instead of settling back. */
export const openDistance = 40;
/** Release distance that deletes at once: 60% of the row, at least 160 px. */
export const deleteDistance = (width: number) => Math.max(160, width * 0.6);

export type SwipeRelease = 'close' | 'open' | 'delete';
/** What releasing a swipe `distance` px from the right does on a row. */
export function swipeRelease(distance: number, width: number): SwipeRelease {
  if (distance >= deleteDistance(width)) return 'delete';
  return distance >= openDistance ? 'open' : 'close';
}

/** The entries a swipe deletes: the whole selection when the swiped row is
 * part of it, otherwise only that row. */
export function swipeDeleteIds(id: string, selected: string[]): string[] {
  return selected.includes(id) ? [...selected] : [id];
}

/** Right-to-left touch swipes slide a row over a delete action, in two
 * levels: a deep swipe deletes at once; a short one leaves the row open on a
 * `[data-swipe-confirm]` button, which deletes when tapped. Tapping the row or
 * elsewhere, or swiping it back, closes it. Scrolls, holds and controls are
 * left alone. Styling reads `data-swipe` (drag/open/settle),
 * `data-swipe-armed` and `--swipe-x` (px, <= 0). */
export function swipeDelete(node: HTMLElement, options: SwipeDeleteOptions) {
  let current = options;
  let open = false;
  let pointer:
    | {
        id: number;
        x: number;
        y: number;
        base: number;
        started: number;
        state: 'pending' | 'swiping' | 'canceled';
      }
    | undefined;
  let settling: ReturnType<typeof setTimeout> | undefined;
  let ignoreClickUntil = 0;

  const width = () => node.offsetWidth;
  function slide(offset: number, mode: 'drag' | 'open' | 'settle') {
    clearTimeout(settling);
    node.dataset.swipe = mode;
    node.style.setProperty('--swipe-x', `${offset}px`);
    node.toggleAttribute(
      'data-swipe-armed',
      mode === 'drag' && -offset >= deleteDistance(width()),
    );
  }
  function setOpen(next: boolean) {
    open = next;
    if (next) window.addEventListener('pointerdown', outside, true);
    else window.removeEventListener('pointerdown', outside, true);
  }
  function close() {
    setOpen(false);
    slide(0, 'settle');
    settling = setTimeout(() => {
      delete node.dataset.swipe;
      node.removeAttribute('data-swipe-armed');
      node.style.removeProperty('--swipe-x');
    }, settleMs);
  }
  function reveal() {
    setOpen(true);
    slide(-revealWidth, 'open');
  }
  async function commit() {
    setOpen(false);
    slide(-width(), 'settle');
    try {
      await current.remove();
    } catch {
      // `remove` reports failures; the row just returns.
    }
    close();
  }
  function outside(event: Event) {
    if (!node.contains(event.target as Node)) close();
  }

  function start(event: PointerEvent) {
    if (event.pointerType !== 'touch') return;
    if (!event.isPrimary) {
      if (pointer?.state === 'swiping') close();
      pointer = undefined;
      return;
    }
    if (!current.enabled || (event.target as Element).closest(interactive))
      return;
    pointer = {
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      base: open ? -revealWidth : 0,
      started: Date.now(),
      state: 'pending',
    };
  }
  function move(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id) return;
    const x = event.clientX - pointer.x;
    const y = event.clientY - pointer.y;
    if (pointer.state === 'pending') {
      if (Math.hypot(x, y) <= movementTolerance) return;
      // Holds belong to selection, scrolls to the page and, unless the row
      // is open, rightward swipes to day navigation.
      const held = Date.now() - pointer.started >= selectionHoldMs;
      const rightward = x >= 0 && !open;
      pointer.state =
        held || rightward || Math.abs(y) >= Math.abs(x)
          ? 'canceled'
          : 'swiping';
    }
    if (pointer.state === 'swiping')
      slide(Math.max(-width(), Math.min(0, pointer.base + x)), 'drag');
  }
  function finish(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id) return;
    if (event.type === 'pointerup') move(event);
    const gesture = pointer;
    pointer = undefined;
    if (gesture.state === 'pending' && open && event.type === 'pointerup') {
      // A tap on an open row only closes it.
      ignoreClickUntil = Date.now() + 800;
      close();
      return;
    }
    if (gesture.state !== 'swiping') return;
    if (event.type === 'pointercancel' || !current.enabled) {
      close();
      return;
    }
    const distance = -(gesture.base + event.clientX - gesture.x);
    const release = swipeRelease(distance, width());
    if (release === 'delete') void commit();
    else if (release === 'open') reveal();
    else close();
  }
  function click(event: MouseEvent) {
    if ((event.target as Element).closest('[data-swipe-confirm]')) {
      event.preventDefault();
      event.stopImmediatePropagation();
      if (open) void commit();
    } else if (Date.now() < ignoreClickUntil) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  }

  node.addEventListener('pointerdown', start);
  node.addEventListener('pointermove', move);
  node.addEventListener('pointerup', finish);
  node.addEventListener('pointercancel', finish);
  node.addEventListener('click', click, true);
  return {
    update(options: SwipeDeleteOptions) {
      current = options;
      if (options.enabled) return;
      if (open || pointer?.state === 'swiping') close();
      pointer = undefined;
    },
    destroy() {
      clearTimeout(settling);
      setOpen(false);
      node.removeEventListener('pointerdown', start);
      node.removeEventListener('pointermove', move);
      node.removeEventListener('pointerup', finish);
      node.removeEventListener('pointercancel', finish);
      node.removeEventListener('click', click, true);
    },
  };
}
