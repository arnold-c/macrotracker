import { swipe, type SwipeOptions } from '../ui/swipe';

type Options = Omit<SwipeOptions, 'ignore'>;
const interactive =
  'input, textarea, select, form, a, button:not(.entry-name):not(.hour-select), .diary-drag-start, [contenteditable]';

/** Horizontal touch swipes change days, without consuming scrolls, holds or form gestures. */
export function swipeDays(node: HTMLElement, options: Options) {
  const action = swipe(node, { ...options, ignore: interactive });
  return {
    update: (next: Options) => action.update({ ...next, ignore: interactive }),
    destroy: action.destroy,
  };
}
