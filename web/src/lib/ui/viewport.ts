/** The app's mobile breakpoint; keep in step with app.css. */
export const mobileViewport = '(max-width: 899.98px)';

export function isMobileViewport(): boolean {
  return (
    typeof matchMedia === 'function' && matchMedia(mobileViewport).matches
  );
}

type VisualViewportLike = Pick<
  VisualViewport,
  'height' | 'offsetTop' | 'addEventListener' | 'removeEventListener'
>;

/** Expose the visible viewport as CSS variables, so a fixed full-screen
 * view can keep its bottom controls above an on-screen keyboard (iOS
 * overlays the keyboard rather than resizing the layout viewport). */
export function fitVisualViewport(
  node: HTMLElement,
  viewport: VisualViewportLike | null = typeof window === 'undefined'
    ? null
    : window.visualViewport,
) {
  if (!viewport) return;
  const fit = () => {
    node.style.setProperty('--viewport-height', `${viewport.height}px`);
    node.style.setProperty('--viewport-top', `${viewport.offsetTop}px`);
  };
  fit();
  viewport.addEventListener('resize', fit);
  viewport.addEventListener('scroll', fit);
  return {
    destroy() {
      viewport.removeEventListener('resize', fit);
      viewport.removeEventListener('scroll', fit);
    },
  };
}
