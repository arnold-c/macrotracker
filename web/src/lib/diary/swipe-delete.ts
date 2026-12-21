import type { Direction } from '../ui/swipe';
import { selectionHoldMs } from './hold-to-select';
import { interactive } from './swipe-days';

export type SwipeDeleteOptions = {
  enabled: boolean;
  /** Other rows that move and are deleted with this one (its selection). */
  group: () => HTMLElement[];
  /** Deletes the swiped entries and reports its own failures; the rows
   * slide back once it finishes. */
  remove: () => Promise<void> | void;
};
const movementTolerance = 10;
const settleMs = 200;
const ignoreClickMs = 800;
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

/** Marks rows whose swipe-to-delete is enabled. */
const enabledRow = 'data-swipe-delete';
/** Whether a swipe-delete row owns a page swipe in `direction` (1 is
 * leftward) starting on `start`: leftward swipes on enabled rows, and any
 * swipe on one that is open or settling. */
export function swipeDeleteClaims(direction: Direction, start: Element) {
  const row = start.closest(`[${enabledRow}]`);
  return !!row && (direction === 1 || row.hasAttribute('data-swipe'));
}

type Mode = 'drag' | 'open' | 'settle';
type Group = { rows: HTMLElement[]; remove: SwipeDeleteOptions['remove'] };

/** Creates a swipe-to-delete action for a list of rows; its rows share
 * which group, if any, is open.
 *
 * Right-to-left touch swipes slide a row, with its `group`, over a delete
 * action in two levels: a deep swipe deletes at once; a short one leaves the
 * rows open on `[data-swipe-confirm]` buttons, any of which deletes when
 * tapped. Tapping a row or elsewhere, or swiping back, closes them. Scrolls,
 * holds and controls are left alone; `swipeDeleteClaims` tells page swipes
 * which gestures the rows own. Styling reads `data-swipe` (drag/open/settle),
 * `data-swipe-armed` and `--swipe-x` (px, <= 0). */
export function swipeDeleteRows() {
  let opened: Group | undefined;
  const settling = new WeakMap<HTMLElement, ReturnType<typeof setTimeout>>();

  function slide(
    rows: HTMLElement[],
    offset: number,
    mode: Mode,
    armed = false,
  ) {
    for (const row of rows) {
      clearTimeout(settling.get(row));
      row.dataset.swipe = mode;
      row.style.setProperty('--swipe-x', `${offset}px`);
      row.toggleAttribute('data-swipe-armed', armed);
    }
  }
  function settle(rows: HTMLElement[]) {
    slide(rows, 0, 'settle');
    for (const row of rows) {
      const timer = setTimeout(() => {
        delete row.dataset.swipe;
        row.removeAttribute('data-swipe-armed');
        row.style.removeProperty('--swipe-x');
      }, settleMs);
      settling.set(row, timer);
    }
  }
  function setOpened(group: Group | undefined) {
    opened = group;
    if (group) window.addEventListener('pointerdown', outside, true);
    else window.removeEventListener('pointerdown', outside, true);
  }
  function open(group: Group) {
    setOpened(group);
    slide(group.rows, -revealWidth, 'open');
  }
  function close() {
    if (!opened) return;
    const { rows } = opened;
    setOpened(undefined);
    settle(rows);
  }
  async function commit({ rows, remove }: Group, width: number) {
    if (opened) setOpened(undefined);
    slide(rows, -width, 'settle');
    try {
      await remove();
    } catch {
      // `remove` reports failures; the rows just return.
    }
    settle(rows);
  }
  const inOpened = (row: HTMLElement) => !!opened?.rows.includes(row);
  function outside(event: Event) {
    const target = event.target as Node;
    if (!opened?.rows.some((row) => row.contains(target))) close();
  }

  return function swipeDelete(node: HTMLElement, options: SwipeDeleteOptions) {
    let current = options;
    let pointer:
      | {
          id: number;
          x: number;
          y: number;
          started: number;
          state: 'pending' | 'swiping' | 'canceled';
          base: number;
          group: Group;
        }
      | undefined;
    let ignoreClickUntil = 0;
    const groupOf = (): Group => ({
      rows: [node, ...current.group().filter((row) => row !== node)],
      remove: current.remove,
    });
    node.toggleAttribute(enabledRow, current.enabled);

    function start(event: PointerEvent) {
      if (event.pointerType !== 'touch') return;
      if (!event.isPrimary) {
        if (pointer?.state === 'swiping') settle(pointer.group.rows);
        pointer = undefined;
        return;
      }
      if (!current.enabled || (event.target as Element).closest(interactive))
        return;
      const reopening = opened && inOpened(node);
      pointer = {
        id: event.pointerId,
        x: event.clientX,
        y: event.clientY,
        started: Date.now(),
        state: 'pending',
        base: reopening ? -revealWidth : 0,
        group: reopening && opened ? opened : groupOf(),
      };
    }
    function move(event: PointerEvent) {
      if (!pointer || event.pointerId !== pointer.id) return;
      const x = event.clientX - pointer.x;
      const y = event.clientY - pointer.y;
      if (pointer.state === 'pending') {
        if (Math.hypot(x, y) <= movementTolerance) return;
        // Holds belong to selection, scrolls to the page and, unless the
        // rows are open, rightward swipes to day navigation.
        const held = Date.now() - pointer.started >= selectionHoldMs;
        const rightward = x >= 0 && pointer.base === 0;
        pointer.state =
          held || rightward || Math.abs(y) >= Math.abs(x)
            ? 'canceled'
            : 'swiping';
      }
      if (pointer.state !== 'swiping') return;
      const width = node.offsetWidth;
      const offset = Math.max(-width, Math.min(0, pointer.base + x));
      slide(
        pointer.group.rows,
        offset,
        'drag',
        -offset >= deleteDistance(width),
      );
    }
    function finish(event: PointerEvent) {
      if (!pointer || event.pointerId !== pointer.id) return;
      if (event.type === 'pointerup') move(event);
      const gesture = pointer;
      pointer = undefined;
      const tapped = gesture.state === 'pending' && event.type === 'pointerup';
      if (tapped && gesture.base < 0) {
        // A tap on an open row only closes the rows.
        ignoreClickUntil = Date.now() + ignoreClickMs;
        close();
        return;
      }
      if (gesture.state !== 'swiping') return;
      if (event.type === 'pointercancel' || !current.enabled) {
        if (gesture.base < 0) close();
        else settle(gesture.group.rows);
        return;
      }
      const distance = -(gesture.base + event.clientX - gesture.x);
      const release = swipeRelease(distance, node.offsetWidth);
      if (release === 'delete') void commit(gesture.group, node.offsetWidth);
      else if (release === 'open') open(gesture.group);
      else if (gesture.base < 0) close();
      else settle(gesture.group.rows);
    }
    function click(event: MouseEvent) {
      const confirm = (event.target as Element).closest('[data-swipe-confirm]');
      if (confirm || Date.now() < ignoreClickUntil) {
        event.preventDefault();
        event.stopImmediatePropagation();
      }
      if (confirm && opened && inOpened(node))
        void commit(opened, node.offsetWidth);
    }

    node.addEventListener('pointerdown', start);
    node.addEventListener('pointermove', move);
    node.addEventListener('pointerup', finish);
    node.addEventListener('pointercancel', finish);
    node.addEventListener('click', click, true);
    return {
      update(options: SwipeDeleteOptions) {
        current = options;
        node.toggleAttribute(enabledRow, options.enabled);
        if (options.enabled) return;
        if (inOpened(node)) close();
        if (pointer?.state === 'swiping') settle(pointer.group.rows);
        pointer = undefined;
      },
      destroy() {
        if (inOpened(node)) close();
        clearTimeout(settling.get(node));
        node.removeAttribute(enabledRow);
        node.removeEventListener('pointerdown', start);
        node.removeEventListener('pointermove', move);
        node.removeEventListener('pointerup', finish);
        node.removeEventListener('pointercancel', finish);
        node.removeEventListener('click', click, true);
      },
    };
  };
}
