// Separate thresholds keep small scroll movements from reversing a fold.
// A manual choice belongs to the current diary date, not the scroll position.
export function overviewFoldedAt(
  top: number,
  folded: boolean,
  manual: boolean,
): boolean {
  if (manual) return folded;
  return folded ? top < 0 : top < -64;
}

type Options = { folded: boolean };

// Keep the expanded page's scroll range during folding. The freed space ends
// up AFTER the entries, not between them and the overview. Otherwise a short
// diary loses scroll range, the browser clamps scrollY, and its overview marker
// crosses the unfolding threshold again.
export function preserveOverviewScrollRange(
  page: HTMLElement,
  options: Options,
) {
  let folded = options.folded;
  let expandedHeight = page.getBoundingClientRect().height;
  let unfolding = false;
  let destroyed = false;
  const originalMinHeight = page.style.minHeight;

  function measure() {
    if (destroyed) return;
    const panel = page.querySelector('.overview');
    if (unfolding && !panel?.getAnimations({ subtree: true }).length)
      unfolding = false;
    if (!folded && !unfolding) {
      page.style.minHeight = originalMinHeight;
      expandedHeight = page.getBoundingClientRect().height;
    }
  }

  const observer = new ResizeObserver(measure);
  observer.observe(page);
  // A capped panel can finish its transition without resizing the page.
  page.addEventListener('transitionend', measure);

  return {
    update(options: Options) {
      if (options.folded === folded) return;
      unfolding = folded && !options.folded;
      folded = options.folded;
      // Reserve BEFORE the first shrinking frame, including reduced motion.
      // The observer retains the last expanded layout before the class changes.
      page.style.minHeight = `${expandedHeight}px`;
      // Wait for Svelte to apply the overview class before checking transitions.
      if (!folded) queueMicrotask(measure);
    },
    destroy() {
      destroyed = true;
      observer.disconnect();
      page.removeEventListener('transitionend', measure);
      page.style.minHeight = originalMinHeight;
    },
  };
}
