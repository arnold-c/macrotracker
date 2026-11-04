import { describe, expect, it } from 'vitest';
import { fitVisualViewport } from './viewport';

function fakeViewport() {
  const listeners = new Map<string, () => void>();
  return {
    height: 800,
    offsetTop: 0,
    listeners,
    addEventListener: (type: string, listener: () => void) =>
      void listeners.set(type, listener),
    removeEventListener: (type: string) => void listeners.delete(type),
  };
}
function fakeNode() {
  const values = new Map<string, string>();
  return {
    values,
    style: { setProperty: (key: string, value: string) => values.set(key, value) },
  };
}

describe('visual viewport fit', () => {
  it('follows the visible area as the keyboard opens, then stops on destroy', () => {
    const viewport = fakeViewport();
    const node = fakeNode();
    const action = fitVisualViewport(
      node as unknown as HTMLElement,
      viewport as unknown as VisualViewport,
    );
    expect(node.values.get('--viewport-height')).toBe('800px');
    viewport.height = 420;
    viewport.offsetTop = 30;
    viewport.listeners.get('resize')!();
    expect(node.values.get('--viewport-height')).toBe('420px');
    expect(node.values.get('--viewport-top')).toBe('30px');
    action!.destroy();
    expect(viewport.listeners.size).toBe(0);
  });

  it('does nothing without a visual viewport', () => {
    expect(fitVisualViewport(fakeNode() as unknown as HTMLElement, null)).toBe(
      undefined,
    );
  });
});
