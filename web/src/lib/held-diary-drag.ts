import type { SelectionHold } from './hold-to-select';

/** Arm the existing drag-handle zone without asking for another touch/hold. */
export function beginHeldDiaryDrag(node: HTMLElement, hold: SelectionHold, onCancel: () => void) {
  if (!hold.isActive()) return;
  const handle = node.querySelector<HTMLElement>('.dnd-handle');
  if (!handle) return;

  // The grip and enabled zone are rendered only after selection. Their original
  // touchstart has already passed. Use the library's mouse-down entry point at
  // the original finger position: it arms a drag without a second touch delay.
  // Forward movement through that same mouse path before native touch handlers
  // run, so their touch-delay guard cannot cancel the already-held gesture.
  // No movement means no drag; lifting simply leaves the food selected.
  handle.dispatchEvent(new MouseEvent('mousedown', {
    bubbles: true, cancelable: true, button: 0, clientX: hold.x, clientY: hold.y
  }));

  // The library handles touchend but not touchcancel. Own these listeners for
  // the rest of the touch, even if starting a drag replaces the original row.
  function cleanup() {
    window.removeEventListener('touchmove', move, { capture: true });
    window.removeEventListener('touchend', cleanup, { capture: true });
    window.removeEventListener('touchcancel', cancel, { capture: true });
    window.removeEventListener('touchstart', additionalTouch, { capture: true });
  }
  function cancel() {
    cleanup();
    onCancel();
    window.dispatchEvent(new MouseEvent('mouseup', { button: 0 }));
  }
  function move(event: TouchEvent) {
    if (event.touches.length !== 1) { cancel(); return; }
    event.preventDefault();
    const touch = event.touches[0];
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: touch.clientX, clientY: touch.clientY }));
  }
  function additionalTouch(event: TouchEvent) {
    if (event.touches.length > 1) cancel();
  }
  window.addEventListener('touchmove', move, { capture: true, passive: false });
  window.addEventListener('touchend', cleanup, { capture: true });
  window.addEventListener('touchcancel', cancel, { capture: true });
  window.addEventListener('touchstart', additionalTouch, { capture: true });
}
