import { selectionHoldMs } from '../diary/hold-to-select';

export type Direction = -1 | 1;
export type SwipeOptions = {
  navigate: (direction: Direction) => void;
  enabled: boolean;
  /** Gestures starting on these elements are left to them. */
  ignore: string;
  /** Swipes another gesture owns in this direction from this start element. */
  claimed?: (direction: Direction, start: Element) => boolean;
};
const movementTolerance = 10;
const swipeDistance = 60;

/** Horizontal touch swipes navigate (-1 back, 1 forward), without consuming
 * scrolls, holds or gestures on `ignore` elements. */
export function swipe(node: HTMLElement, options: SwipeOptions) {
  let current = options;
  let pointer:
    | {
        id: number;
        x: number;
        y: number;
        target: Element;
        started: number;
        moved: boolean;
        canceled: boolean;
      }
    | undefined;
  let ignoreClickUntil = 0;

  function start(event: PointerEvent) {
    if (event.pointerType !== 'touch') return;
    if (!event.isPrimary) {
      if (pointer) pointer.canceled = true;
      return;
    }
    if (!current.enabled || (event.target as Element).closest(current.ignore))
      return;
    pointer = {
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      target: event.target as Element,
      started: Date.now(),
      moved: false,
      canceled: false,
    };
  }
  function move(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id || pointer.canceled) return;
    const x = event.clientX - pointer.x;
    const y = event.clientY - pointer.y;
    if (Math.hypot(x, y) <= movementTolerance) return;
    // A stationary hold belongs to selection, not navigation. Once movement
    // starts promptly, a deliberate slow swipe can take as long as needed.
    if (!pointer.moved && Date.now() - pointer.started >= selectionHoldMs)
      pointer.canceled = true;
    pointer.moved = true;
    if (Math.abs(y) >= Math.abs(x)) pointer.canceled = true;
  }
  function finish(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id) return;
    move(event);
    const gesture = pointer;
    pointer = undefined;
    if (gesture.moved) ignoreClickUntil = Date.now() + 800;
    if (event.type === 'pointercancel' || gesture.canceled || !current.enabled)
      return;
    const x = event.clientX - gesture.x;
    const y = event.clientY - gesture.y;
    if (Math.abs(x) < swipeDistance || Math.abs(x) <= Math.abs(y) * 1.5) return;
    const direction = x > 0 ? -1 : 1;
    if (!current.claimed?.(direction, gesture.target))
      current.navigate(direction);
  }
  function click(event: MouseEvent) {
    if (
      event.detail === 0 ||
      ('pointerType' in event && event.pointerType === 'mouse')
    )
      return;
    if ((event.target as Element).closest(current.ignore)) return;
    if (Date.now() < ignoreClickUntil) {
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
    update(options: SwipeOptions) {
      current = options;
      if (!options.enabled) pointer = undefined;
    },
    destroy() {
      node.removeEventListener('pointerdown', start);
      node.removeEventListener('pointermove', move);
      node.removeEventListener('pointerup', finish);
      node.removeEventListener('pointercancel', finish);
      node.removeEventListener('click', click, true);
    },
  };
}
