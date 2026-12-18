import { expect, it } from 'vitest';
import {
  initialChartView,
  createChartInteraction,
  type ChartRange,
} from './chart-interaction.svelte';
import { resizeWindow, shiftWindow, zoomWindow } from './chart-window';

const dayMs = 86400000;
const time = (date: string) => Date.parse(`${date}T00:00:00Z`);
const fixture = (
  range: Exclude<ChartRange, 'Custom'> = '3M',
  linked = false,
  end?: string,
) => createChartInteraction({
  today: '2026-10-03', initial: initialChartView('2026-10-03', range),
  dates: () => ['2026-01-01', '2026-10-03'],
  startDate: () => undefined, endDate: () => end, linked: () => linked,
});

it('clamps bounded programs at mount and rejects impossible/future end dates', () => {
  const state = fixture('All time', false, '2026-09-01');
  expect(state.selectedEnd).toBe('2026-10-03');
  state.mount();
  expect(state.selectedEnd).toBe('2026-09-01');
  expect(state.range).toBe('All time');
  state.setEnd('2026-02-30');
  expect(state.selectedEnd).toBe('2026-09-01');
  state.setEnd('2026-10-01');
  expect(state.selectedEnd).toBe('2026-09-01');
  state.setEnd('2026-08-01');
  expect(state.selectedEnd).toBe('2026-08-01');
  const report = fixture();
  report.setEnd('2026-11-01');
  expect(report.selectedEnd).toBe('2026-10-03');
});

it('shows a calendar-picked period in either order, clamped to the data', () => {
  const state = fixture();
  state.setPeriod('2026-06-30', '2026-06-01');
  expect(state.range).toBe('Custom');
  expect(state.customWindow).toEqual({
    start: time('2026-06-01'),
    end: time('2026-06-30'),
  });
  expect(state.selectedEnd).toBe('2026-06-30');
  state.setPeriod('2025-12-01', '2026-01-10');
  expect(state.customWindow?.start).toBe(time('2026-01-01'));
  const program = fixture('All time', false, '2026-09-01');
  program.setPeriod('2026-08-01', '2026-09-20');
  expect(program.customWindow?.end).toBe(time('2026-09-01'));
});

it('ignores single-day, invalid or future calendar periods', () => {
  const state = fixture();
  const before = state.view;
  for (const [start, end] of [
    ['2026-06-01', '2026-06-01'],
    ['2026-06-01', '2026-02-30'],
    ['2026-06-01', '2026-11-01'],
  ])
    state.setPeriod(start, end);
  expect(state.view).toEqual(before);
});

it('resizes around the existing window, with exact day-number policy', () => {
  const state = fixture();
  const expected = resizeWindow(
    state.windowStart / dayMs, state.windowEnd / dayMs, 7,
    time(state.earliest) / dayMs, time(state.endpoint) / dayMs,
  );
  state.setRange('1W');
  expect(state.customWindow).toEqual({
    start: expected.start * dayMs, end: expected.end * dayMs,
  });
  expect(state.range).toBe('1W');
  expect(state.duration).toBe(7);
});

it('navigates half-windows and keeps All time navigation disabled', () => {
  const state = fixture();
  state.navigate(1);
  expect(state.view.offset).toBe(45);
  expect(state.canGoForward).toBe(true);
  state.navigate(-1);
  expect(state.view.offset).toBe(0);
  expect(state.canGoForward).toBe(false);
  state.setRange('All time');
  expect(state.customWindow).toBeNull();
  expect(state.canGoBack).toBe(false);
  expect(state.canGoForward).toBe(false);
});

it('shares linked custom windows without resetting another chart to 3M', () => {
  const first = fixture('3M', true);
  const second = fixture('3M', true);
  first.navigate(1);
  expect(first.range).toBe('Custom');
  second.syncWindow(first.customWindow);
  expect(second.customWindow).toEqual(first.customWindow);
  expect(second.range).toBe('Custom');
  second.syncWindow(null);
  expect(second.range).toBe('All time');
  expect(second.customWindow).toBeNull();
});

it('pans, releases and ignores movement after release/cancel', () => {
  const state = fixture('1M');
  const start = state.windowStart;
  state.pointerDown(1, 100);
  state.pointerMove(1, 150, 300);
  expect(state.windowStart).toBe(start - 5 * dayMs);
  expect(state.dragging).toBe(true);
  state.pointerUp(1);
  const released = state.customWindow;
  state.pointerMove(1, 250, 300);
  expect(state.customWindow).toEqual(released);
  expect(state.dragging).toBe(false);
  state.pointerDown(2, 100);
  state.cancel();
  expect(state.hasPointer(2)).toBe(false);
  expect(state.dragging).toBe(false);
  state.pointerMove(2, 250, 300);
  expect(state.customWindow).toEqual(released);
});

it('pinches then rebases remaining pointers on release', () => {
  const state = fixture('1M');
  const expected = zoomWindow(
    state.windowStart / dayMs, state.windowEnd / dayMs, 2,
    time(state.earliest) / dayMs, time(state.endpoint) / dayMs,
  );
  state.pointerDown(1, 100);
  state.pointerDown(2, 200);
  state.pointerMove(2, 300, 300);
  expect(state.customWindow).toEqual({
    start: expected.start * dayMs, end: expected.end * dayMs,
  });
  expect(state.range).toBe('Custom');
  state.pointerUp(2);
  expect(state.dragging).toBe(true);
  expect(state.hasPointer(1)).toBe(true);
  state.pointerMove(1, 160, 300);
  expect(state.customWindow?.start).toBeLessThan(expected.start * dayMs);
  state.pointerUp(1);
  expect(state.dragging).toBe(false);
});

it('ignores tiny initial pinch distances', () => {
  const state = fixture('1M');
  const original = { start: state.windowStart, end: state.windowEnd };
  state.pointerDown(1, 100);
  state.pointerDown(2, 103);
  state.pointerMove(2, 300, 300);
  expect(state.windowStart).toBe(original.start);
  expect(state.windowEnd).toBe(original.end);
  expect(state.customWindow).toBeNull();
});

it.each([0, 0.5, 1])('anchors wheel zoom consistently at %s', (anchor) => {
  const state = fixture('1M');
  const expected = zoomWindow(
    state.windowStart / dayMs, state.windowEnd / dayMs, 2,
    time(state.earliest) / dayMs, time(state.endpoint) / dayMs, anchor,
  );
  state.zoom(2, anchor);
  expect(state.customWindow).toEqual({
    start: expected.start * dayMs, end: expected.end * dayMs,
  });
  expect(state.range).toBe('Custom');
});

it('keeps hover for no-op zoom, clears it on navigation and toggles fixed axes', () => {
  const state = fixture();
  state.hover(3, 80);
  state.zoom(1, 0.5);
  expect(state.hovered).toBe(3);
  expect(state.hoverY).toBe(80);
  state.navigate(1);
  expect(state.hovered).toBeNull();
  expect(state.fixedAxis).toBe(false);
  state.toggleAxis();
  expect(state.fixedAxis).toBe(true);
  state.toggleAxis();
  expect(state.fixedAxis).toBe(false);
});

it('reads live program/data bounds rather than freezing them at construction', () => {
  let start: string | undefined;
  let dates = ['2026-01-01'];
  const state = createChartInteraction({
    today: '2026-10-03', initial: initialChartView('2026-10-03', '3M'),
    dates: () => dates, startDate: () => start, endDate: () => undefined,
    linked: () => false,
  });
  dates = ['2026-02-01'];
  expect(state.earliest).toBe('2026-02-01');
  start = '2026-09-20';
  expect(state.windowStart).toBe(time(start));
});

it('preserves window width when moving the selected end date', () => {
  const state = fixture();
  const previous = { start: state.windowStart, end: state.windowEnd };
  const date = '2026-09-01';
  const expected = shiftWindow(
    previous.start, previous.end, time(date) - previous.end,
    time(state.earliest), time(date),
  );
  state.setEnd(date, true);
  expect(state.customWindow).toEqual(expected);
  expect(state.selectedEnd).toBe(date);
  state.setStart('2026-08-01');
  expect(state.range).toBe('Custom');
  expect(state.windowStart).toBe(time('2026-08-01'));
  state.setStart('2026-02-30');
  expect(state.windowStart).toBe(time('2026-08-01'));
});

it('uses resized geometry during an active pan instead of a frozen viewport', () => {
  const state = fixture('1M');
  const start = state.windowStart;
  state.pointerDown(1, 100);
  state.pointerMove(1, 160, 300);
  expect(state.windowStart).toBe(start - 6 * dayMs);
  state.pointerMove(1, 160, 600);
  expect(state.windowStart).toBe(start - 3 * dayMs);
});

it('uses explicit report or bounded-program defaults without route knowledge', () => {
  expect(initialChartView('2026-10-03', '3M')).toEqual({
    range: '3M', selectedEnd: '2026-10-03', customWindow: null, offset: 0,
  });
  expect(initialChartView('2026-10-03', 'All time').range).toBe('All time');
});
it('restores the caller-selected visit without resetting reviewed windows', () => {
  const saved = {
    range: 'Custom' as const, selectedEnd: '2026-09-01',
    customWindow: { start: 100, end: 200 }, offset: 20,
  };
  expect(initialChartView('2026-10-03', '3M', saved)).toEqual(saved);
  expect(saved.range).toBe('Custom');
  expect(initialChartView('2026-10-03', '3M', null).range).toBe('3M');
});
