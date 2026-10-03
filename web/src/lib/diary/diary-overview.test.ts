import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  overviewFoldedAt,
  preserveOverviewScrollRange,
} from './diary-overview';

let resize: () => void;
const disconnect = vi.fn();
class Page extends EventTarget {
  naturalHeight = 1000;
  style = { minHeight: '' };
  animations: unknown[] = [];
  getBoundingClientRect() {
    return {
      height: Math.max(
        this.naturalHeight,
        parseFloat(this.style.minHeight) || 0,
      ),
    };
  }
  querySelector() {
    return { getAnimations: () => this.animations };
  }
}
function setup() {
  const page = new Page();
  const action = preserveOverviewScrollRange(page as unknown as HTMLElement, {
    folded: false,
  });
  return { page, action };
}
beforeEach(() => {
  disconnect.mockClear();
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(callback: () => void) {
        resize = callback;
      }
      observe() {}
      disconnect = disconnect;
    },
  );
});
afterEach(() => vi.unstubAllGlobals());

describe('diary overview folding', () => {
  it('only folds after scrolling beyond the overview marker', () => {
    for (const top of [200, 0, -10, -64]) {
      expect(overviewFoldedAt(top, false, false)).toBe(false);
    }
    expect(overviewFoldedAt(-65, false, false)).toBe(true);
  });

  it('stays folded until the marker returns to the viewport', () => {
    for (const top of [-100, -65, -64, -10, -1]) {
      expect(overviewFoldedAt(top, true, false)).toBe(true);
    }
    expect(overviewFoldedAt(0, true, false)).toBe(false);
  });

  it.each([true, false])(
    'preserves a manual folded=%s choice at every scroll position',
    (folded) => {
      for (const top of [200, 0, -10, -65, -500]) {
        expect(overviewFoldedAt(top, folded, true)).toBe(folded);
      }
    },
  );

  it.each([
    [800, 200, 180], // short laptop diary
    [700, 300, 280], // short phone diary
  ])(
    'keeps the scroll range on a %s px viewport throughout folding',
    (viewport, scrollTop, loss) => {
      const { page, action } = setup();
      const markerTop = scrollTop - 80;
      expect(overviewFoldedAt(markerTop - scrollTop, false, false)).toBe(true);
      action.update({ folded: true });
      for (const fraction of [0.25, 0.5, 0.75, 1]) {
        page.naturalHeight = 1000 - loss * fraction;
        resize();
        // Model the browser clamping to the bottom of the document.
        const clamped = Math.min(
          scrollTop,
          page.getBoundingClientRect().height - viewport,
        );
        expect(clamped).toBe(scrollTop);
        expect(overviewFoldedAt(markerTop - clamped, true, false)).toBe(true);
      }
    },
  );

  it('reserves the last expanded layout even when reduced motion folds immediately', () => {
    const { page, action } = setup();
    page.naturalHeight = 800; // class applied before the action update
    action.update({ folded: true });
    resize();
    expect(page.getBoundingClientRect().height).toBe(1000);
  });

  it('tracks diary content changes before folding', () => {
    const { page, action } = setup();
    page.naturalHeight = 1500;
    resize();
    action.update({ folded: true });
    page.naturalHeight = 1200;
    resize();
    expect(page.getBoundingClientRect().height).toBe(1500);
  });

  it('does not change the fold or scroll floor when selection actions grow or shrink', () => {
    const { page, action } = setup();
    action.update({ folded: true });
    page.naturalHeight = 1200; // selected-item actions add enough content
    action.update({ folded: true });
    resize();
    expect(page.getBoundingClientRect().height).toBe(1200);
    page.naturalHeight = 800; // clearing selection still retains the folding floor
    resize();
    expect(page.getBoundingClientRect().height).toBe(1000);
    expect(overviewFoldedAt(-80, true, false)).toBe(true);
  });

  it('does not reserve space on an unfolded diary', () => {
    const { page } = setup();
    page.naturalHeight = 600;
    resize();
    expect(page.style.minHeight).toBe('');
    expect(page.getBoundingClientRect().height).toBe(600);
  });

  it('holds the floor through expansion and releases it after the transition', async () => {
    const { page, action } = setup();
    action.update({ folded: true });
    page.naturalHeight = 800;
    resize();
    action.update({ folded: false });
    page.animations = [{}]; // Svelte applies the class after the action update
    await Promise.resolve();
    expect(page.style.minHeight).toBe('1000px');
    action.update({ folded: false }); // unrelated render must not interrupt expansion
    resize();
    expect(page.style.minHeight).toBe('1000px');
    page.naturalHeight = 1000;
    page.animations = [];
    page.dispatchEvent(new Event('transitionend'));
    expect(page.style.minHeight).toBe('');
  });

  it('releases the floor without transition events for reduced motion or a wide viewport', async () => {
    const { page, action } = setup();
    action.update({ folded: true });
    page.naturalHeight = 800;
    resize();
    action.update({ folded: false });
    await Promise.resolve();
    expect(page.style.minHeight).toBe('');
    expect(page.getBoundingClientRect().height).toBe(800);
  });

  it('restores styles and disconnects on navigation, including pending expansion', async () => {
    const page = new Page();
    page.style.minHeight = '20px';
    const action = preserveOverviewScrollRange(page as unknown as HTMLElement, {
      folded: false,
    });
    action.update({ folded: true });
    action.update({ folded: false });
    action.destroy();
    await Promise.resolve();
    expect(page.style.minHeight).toBe('20px');
    expect(disconnect).toHaveBeenCalledOnce();
  });
});
