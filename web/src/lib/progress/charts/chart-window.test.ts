import { describe, expect, it } from 'vitest';
import {
  resizeWindow,
  shiftWindow,
  wheelZoomScale,
  zoomWindow,
} from './chart-window';

describe('chart window gestures', () => {
  it('resizes presets around the visible center, not the latest date', () => {
    expect(resizeWindow(20, 60, 7, 0, 200)).toEqual({ start: 37, end: 43 });
    expect(resizeWindow(37, 43, 31, 0, 200)).toEqual({ start: 25, end: 55 });
    expect(resizeWindow(20, 60, 14, 0, 200)).toEqual({ start: 34, end: 47 });
  });

  it('clamps preset windows at history and program boundaries', () => {
    expect(resizeWindow(0, 6, 31, 0, 100)).toEqual({ start: 0, end: 30 });
    expect(resizeWindow(94, 100, 31, 0, 100)).toEqual({ start: 70, end: 100 });
    expect(resizeWindow(40, 60, 365, 30, 80)).toEqual({ start: 30, end: 80 });
    expect(resizeWindow(50, 50, 7, 50, 50)).toEqual({ start: 50, end: 50 });
  });

  it('moves a historical preset to today without increasing its length', () => {
    const historical = resizeWindow(20, 60, 30, 0, 200);
    const today = shiftWindow(
      historical.start,
      historical.end,
      200 - historical.end,
      0,
      200,
    );
    expect(today).toEqual({ start: 171, end: 200 });
    expect(today.end - today.start).toBe(historical.end - historical.start);
  });

  it('keeps a dragged preset identical to reselecting it at the new position', () => {
    for (const days of [7, 14, 30, 90, 180, 365]) {
      const preset = resizeWindow(400, 500, days, 0, 1000);
      for (const shift of [-1000, -20, 20, 1000]) {
        const moved = shiftWindow(preset.start, preset.end, shift, 0, 1000);
        expect(moved.end - moved.start + 1).toBe(days);
        expect(resizeWindow(moved.start, moved.end, days, 0, 1000)).toEqual(
          moved,
        );
      }
    }
  });

  it('moves custom and single-day windows to the latest date unchanged in length', () => {
    expect(shiftWindow(20, 65, 135, 0, 200)).toEqual({ start: 155, end: 200 });
    expect(shiftWindow(50, 50, 150, 50, 200)).toEqual({ start: 200, end: 200 });
  });

  it('zooms in when scrolling up and out when scrolling down, for pixels and lines', () => {
    expect(wheelZoomScale(-100, 0)).toBeGreaterThan(1);
    expect(wheelZoomScale(100, 0)).toBeLessThan(1);
    expect(wheelZoomScale(-3, 1)).toBeGreaterThan(1);
    expect(wheelZoomScale(3, 1)).toBeLessThan(1);
    expect(wheelZoomScale(0, 0)).toBe(1);
    const zoomed = zoomWindow(20, 60, wheelZoomScale(-100, 0), 0, 100);
    expect(zoomed.end - zoomed.start).toBeLessThan(40);
    const restored = zoomWindow(
      zoomed.start,
      zoomed.end,
      wheelZoomScale(100, 0),
      0,
      100,
    );
    expect(restored.end - restored.start).toBeGreaterThan(
      zoomed.end - zoomed.start,
    );
  });

  it('zooms both ends around the middle of the visible window', () => {
    expect(zoomWindow(20, 60, 2, 0, 100)).toEqual({ start: 30, end: 50 });
    expect(zoomWindow(30, 50, 0.5, 0, 100)).toEqual({ start: 20, end: 60 });
  });

  it('keeps the cursor date under the same plot position when zooming', () => {
    expect(zoomWindow(20, 60, 2, 0, 100, 0)).toEqual({ start: 20, end: 40 });
    expect(zoomWindow(20, 60, 2, 0, 100, 0.25)).toEqual({ start: 25, end: 45 });
    expect(zoomWindow(20, 60, 2, 0, 100, 1)).toEqual({ start: 40, end: 60 });
    expect(zoomWindow(25, 45, 0.5, 0, 100, 0.25)).toEqual({
      start: 20,
      end: 60,
    });
  });

  it('clamps cursor-anchored zoom to the available dates and plot edges', () => {
    expect(zoomWindow(0, 40, 0.5, 0, 100, 0.25)).toEqual({ start: 0, end: 80 });
    expect(zoomWindow(60, 100, 0.5, 0, 100, 0.75)).toEqual({
      start: 20,
      end: 100,
    });
    expect(zoomWindow(20, 60, 2, 0, 100, -1)).toEqual({ start: 20, end: 40 });
    expect(zoomWindow(20, 60, 2, 0, 100, 2)).toEqual({ start: 40, end: 60 });
  });

  it('keeps the whole window within the available dates', () => {
    expect(zoomWindow(60, 100, 0.5, 0, 100)).toEqual({ start: 20, end: 100 });
    expect(zoomWindow(0, 100, 0.1, 0, 100)).toEqual({ start: 0, end: 100 });
    expect(shiftWindow(20, 40, -100, 0, 100)).toEqual({ start: 0, end: 20 });
    expect(zoomWindow(50, 51, 10, 0, 100)).toEqual({ start: 50, end: 51 });
    expect(zoomWindow(0, 0, 2, 0, 0)).toEqual({ start: 0, end: 0 });
  });
});
