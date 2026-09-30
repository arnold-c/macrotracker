export const selectionHoldMs = 450;
const movementTolerance = 10;
const interactive = 'input, button, a, form, label, .dnd-handle';

/** Touch rows select on a stationary hold, not a tap or swipe. Mouse/keyboard clicks are unchanged. */
export function holdToSelect(node: HTMLElement, select: () => void) {
  let onSelect = select;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pointer: { id: number; x: number; y: number } | undefined;
  let ignoreClickUntil = 0;
  const isInteractive = (event: Event) => (event.target as HTMLElement).closest(interactive);
  const cancelHold = () => { clearTimeout(timer); timer = undefined; };

  function start(event: PointerEvent) {
    if (event.pointerType !== 'touch') return;
    if (!event.isPrimary) { cancelHold(); return; }
    if (isInteractive(event)) return;
    cancelHold();
    pointer = { id: event.pointerId, x: event.clientX, y: event.clientY };
    ignoreClickUntil = Infinity;
    timer = setTimeout(() => { timer = undefined; onSelect(); }, selectionHoldMs);
    // Do not preventDefault or capture the pointer: the browser must remain free to scroll.
  }
  function move(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id) return;
    if (Math.hypot(event.clientX - pointer.x, event.clientY - pointer.y) > movementTolerance) cancelHold();
  }
  function finish(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id) return;
    cancelHold();
    pointer = undefined;
    ignoreClickUntil = Date.now() + 800;
  }
  function click(event: MouseEvent) {
    if (event.detail === 0 || isInteractive(event)) return;
    if ('pointerType' in event && event.pointerType === 'mouse') return;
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
  window.addEventListener('scroll', cancelHold, true);
  return {
    update(select: () => void) { onSelect = select; },
    destroy() {
      cancelHold();
      node.removeEventListener('pointerdown', start);
      node.removeEventListener('pointermove', move);
      node.removeEventListener('pointerup', finish);
      node.removeEventListener('pointercancel', finish);
      node.removeEventListener('click', click, true);
      window.removeEventListener('scroll', cancelHold, true);
    }
  };
}
