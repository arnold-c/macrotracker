import { describe, expect, it } from 'vitest';
import { arrowDirection } from './arrow-keys';

const key = (name: string, init: Record<string, unknown> = {}) => ({
  key: name,
  defaultPrevented: false,
  altKey: false,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  target: null,
  ...init,
});

describe('arrowDirection', () => {
  it('maps left and right arrows', () => {
    expect(arrowDirection(key('ArrowLeft'))).toBe(-1);
    expect(arrowDirection(key('ArrowRight'))).toBe(1);
  });
  it('ignores other keys and modified arrows', () => {
    expect(arrowDirection(key('ArrowUp'))).toBeNull();
    expect(arrowDirection(key('ArrowLeft', { shiftKey: true }))).toBeNull();
    expect(arrowDirection(key('ArrowLeft', { metaKey: true }))).toBeNull();
  });
  it('ignores arrows typed into form controls', () => {
    const target = {
      closest: (selector: string) => (selector.includes('input') ? {} : null),
    };
    expect(arrowDirection(key('ArrowLeft', { target }))).toBeNull();
  });
});
