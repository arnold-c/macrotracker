import { selectionHoldMs } from './hold-to-select';

type Direction = -1 | 1;
type Options = { navigate: (direction: Direction) => void; enabled: boolean };
const movementTolerance = 10;
const swipeDistance = 60;
const interactive =
  'input, textarea, select, form, a, button:not(.entry-name):not(.hour-select), .diary-drag-start, [contenteditable]';

/** Horizontal touch swipes change days, without consuming scrolls, holds or form gestures. */
export function swipeDays(node: HTMLElement, options: Options) {
  let current = options;
  let pointer:
    | {
        id: number;
        x: number;
        y: number;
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
    if (!current.enabled || (event.target as Element).closest(interactive))
      return;
    pointer = {
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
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
    if (Math.abs(x) >= swipeDistance && Math.abs(x) > Math.abs(y) * 1.5) {
      current.navigate(x > 0 ? -1 : 1);
    }
  }
  function click(event: MouseEvent) {
    if (
      event.detail === 0 ||
      ('pointerType' in event && event.pointerType === 'mouse')
    )
      return;
    if ((event.target as Element).closest(interactive)) return;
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
    update(options: Options) {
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
