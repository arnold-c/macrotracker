type KeyEvent = Pick<
  KeyboardEvent,
  'key' | 'defaultPrevented' | 'altKey' | 'ctrlKey' | 'metaKey' | 'shiftKey'
> & { target: EventTarget | null };

// Maps plain Left/Right arrow presses to -1/+1, ignoring keys meant for form controls.
export function arrowDirection(event: KeyEvent): -1 | 1 | null {
  if (
    event.defaultPrevented ||
    event.altKey ||
    event.ctrlKey ||
    event.metaKey ||
    event.shiftKey
  )
    return null;
  if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return null;
  const target = event.target as
    (Element & { isContentEditable?: boolean }) | null;
  if (target?.isContentEditable || target?.closest?.('input, textarea, select'))
    return null;
  return event.key === 'ArrowLeft' ? -1 : 1;
}
