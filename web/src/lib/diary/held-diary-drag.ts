import type { SelectionHold } from './hold-to-select';

type Point = { x: number; y: number };
type HeldDragCallbacks = {
  onRelease: (moved: boolean) => void;
  onCancel: () => void;
};

/** The hidden endpoint enables the library's zone without a visible grip. */
export function armDiaryDrag(node: HTMLElement, point: Point): boolean {
  const handle = node.querySelector<HTMLElement>('.diary-drag-start');
  if (!handle) return false;
  handle.dispatchEvent(
    new MouseEvent('mousedown', {
      bubbles: true,
      cancelable: true,
      button: 0,
      clientX: point.x,
      clientY: point.y,
    }),
  );
  return true;
}

/** Track a held touch immediately; arm dragging after selection has rendered. */
export function beginHeldDiaryDrag(
  node: HTMLElement,
  hold: SelectionHold,
  callbacks: HeldDragCallbacks,
) {
  if (!hold.isActive()) return;
  let finished = false;
  let armed = false;
  let moved = false;
  let position: Point = { x: hold.x, y: hold.y };

  // Own these listeners for the whole touch, including selection's async render
  // and row replacement by the drag zone. Movement is latched, never inferred
  // from the final position: moving away and back must NOT reveal the menu.
  function cleanup() {
    finished = true;
    window.removeEventListener('touchmove', move, { capture: true });
    window.removeEventListener('touchend', release, { capture: true });
    window.removeEventListener('touchcancel', cancel, { capture: true });
    window.removeEventListener('touchstart', additionalTouch, {
      capture: true,
    });
  }
  function release() {
    cleanup();
    callbacks.onRelease(moved);
  }
  function cancel() {
    cleanup();
    callbacks.onCancel();
    // The library handles touchend but not touchcancel.
    if (armed) window.dispatchEvent(new MouseEvent('mouseup', { button: 0 }));
  }
  function forwardMove() {
    // Use the mouse path before native touch handlers run, so their touch-delay
    // guard cannot cancel this already-held gesture or require another hold.
    window.dispatchEvent(
      new MouseEvent('mousemove', { clientX: position.x, clientY: position.y }),
    );
  }
  function move(event: TouchEvent) {
    if (event.touches.length !== 1) {
      cancel();
      return;
    }
    event.preventDefault();
    const touch = event.touches[0];
    position = { x: touch.clientX, y: touch.clientY };
    moved ||= position.x !== hold.x || position.y !== hold.y;
    if (armed) forwardMove();
  }
  function additionalTouch(event: TouchEvent) {
    if (event.touches.length > 1) cancel();
  }
  window.addEventListener('touchmove', move, { capture: true, passive: false });
  window.addEventListener('touchend', release, { capture: true });
  window.addEventListener('touchcancel', cancel, { capture: true });
  window.addEventListener('touchstart', additionalTouch, { capture: true });

  return {
    arm() {
      if (finished || !hold.isActive() || armed) return;
      // The endpoint and enabled zone appear only after selection's render.
      // Arming alone does not move anything: a stationary release just selects.
      armed = armDiaryDrag(node, hold);
      if (armed && moved) forwardMove();
    },
  };
}
