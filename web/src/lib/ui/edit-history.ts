/** Undo/redo stacks of whole-value snapshots. */
export interface EditHistory<T> {
  past: T[];
  future: T[];
}

export const emptyHistory = <T>(): EditHistory<T> => ({ past: [], future: [] });

/** Remember the value before a change; a new change clears redo. */
export const record = <T>(
  history: EditHistory<T>,
  previous: T,
  limit = 100,
): EditHistory<T> => ({
  past: [...history.past, previous].slice(-limit),
  future: [],
});

export function undo<T>(
  history: EditHistory<T>,
  current: T,
): { history: EditHistory<T>; value: T } | null {
  if (!history.past.length) return null;
  return {
    value: history.past.at(-1)!,
    history: {
      past: history.past.slice(0, -1),
      future: [current, ...history.future],
    },
  };
}

export function redo<T>(
  history: EditHistory<T>,
  current: T,
): { history: EditHistory<T>; value: T } | null {
  if (!history.future.length) return null;
  return {
    value: history.future[0],
    history: {
      past: [...history.past, current],
      future: history.future.slice(1),
    },
  };
}

/** Cmd/Ctrl+Z undoes; Cmd/Ctrl+Shift+Z or Ctrl+Y redoes. */
export function historyKey(
  event: Pick<
    KeyboardEvent,
    'key' | 'metaKey' | 'ctrlKey' | 'shiftKey' | 'altKey'
  >,
): 'undo' | 'redo' | null {
  if (!(event.metaKey || event.ctrlKey) || event.altKey) return null;
  const key = event.key.toLowerCase();
  if (key === 'z') return event.shiftKey ? 'redo' : 'undo';
  if (key === 'y' && event.ctrlKey && !event.shiftKey) return 'redo';
  return null;
}
