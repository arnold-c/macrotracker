export const selectionHoldMs = 450;
const movementTolerance = 10;
const interactive = 'input, button:not(.entry-name):not(.hour-select), a, form, label, .dnd-handle';

/** Touch holds select; taps reach normal edit/selection handlers. Swipes and post-hold clicks are suppressed. */
export function holdToSelect(node: HTMLElement, select: () => void) {
  let onSelect = select;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pointer: { id: number; x: number; y: number } | undefined;
  let ignoreClickUntil = 0;
  let suppressClick = false;
  const isInteractive = (event: Event) => (event.target as HTMLElement).closest(interactive);
  const cancelHold = () => { clearTimeout(timer); timer = undefined; suppressClick = true; };

  function start(event: PointerEvent) {
    if (event.pointerType !== 'touch') return;
    if (!event.isPrimary) { cancelHold(); return; }
    if (isInteractive(event)) return;
    cancelHold();
    pointer = { id: event.pointerId, x: event.clientX, y: event.clientY };
    ignoreClickUntil = Infinity;
    suppressClick = false;
    timer = setTimeout(() => { timer = undefined; suppressClick = true; onSelect(); }, selectionHoldMs);
    // Do not preventDefault or capture the pointer: the browser must remain free to scroll.
  }
  function move(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id) return;
    if (Math.hypot(event.clientX - pointer.x, event.clientY - pointer.y) > movementTolerance) cancelHold();
  }
  function finish(event: PointerEvent) {
    if (!pointer || event.pointerId !== pointer.id) return;
    if (event.type === 'pointercancel') suppressClick = true;
    clearTimeout(timer);
    timer = undefined;
    pointer = undefined;
    ignoreClickUntil = suppressClick ? Date.now() + 800 : 0;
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
