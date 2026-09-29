import { describe, expect, it } from 'vitest';
import { shiftWindow, zoomWindow } from './chart-window';

describe('chart window gestures', () => {
  it('zooms both ends around the middle of the visible window', () => {
    expect(zoomWindow(20, 60, 2, 0, 100)).toEqual({ start: 30, end: 50 });
    expect(zoomWindow(30, 50, 0.5, 0, 100)).toEqual({ start: 20, end: 60 });
  });

  it('keeps the whole window within the available dates', () => {
    expect(zoomWindow(60, 100, 0.5, 0, 100)).toEqual({ start: 20, end: 100 });
    expect(zoomWindow(0, 100, 0.1, 0, 100)).toEqual({ start: 0, end: 100 });
    expect(shiftWindow(20, 40, -100, 0, 100)).toEqual({ start: 0, end: 20 });
    expect(zoomWindow(50, 51, 10, 0, 100)).toEqual({ start: 50, end: 51 });
    expect(zoomWindow(0, 0, 2, 0, 0)).toEqual({ start: 0, end: 0 });
  });
});
