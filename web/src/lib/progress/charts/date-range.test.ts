import { describe, expect, it } from 'vitest';
import {
  dayRole,
  idle,
  previewPeriod,
  shiftMonth,
  tapDay,
  type Selection,
} from './date-range';
import picker from './DateRangePicker.svelte?raw';

const period = { start: '2026-06-10', end: '2026-06-20' };

describe('choosing a new range', () => {
  it('anchors on a day that is not an end, then completes on the second', () => {
    const first = tapDay(idle, '2026-06-01', period);
    expect(first).toEqual({ selection: { mode: 'anchor', day: '2026-06-01' } });
    expect(tapDay(first.selection, '2026-06-05', period)).toEqual({
      selection: idle,
      period: { start: '2026-06-01', end: '2026-06-05' },
    });
  });

  it('accepts the end before the start, and cancels on the same day', () => {
    const anchor: Selection = { mode: 'anchor', day: '2026-06-05' };
    expect(tapDay(anchor, '2026-06-01', period).period).toEqual({
      start: '2026-06-01',
      end: '2026-06-05',
    });
    expect(tapDay(anchor, '2026-06-05', period)).toEqual({ selection: idle });
  });
});

describe('moving one end of the range', () => {
  it('picks up the start or end when tapped', () => {
    expect(tapDay(idle, '2026-06-10', period).selection).toEqual({
      mode: 'move',
      edge: 'start',
    });
    expect(tapDay(idle, '2026-06-20', period).selection).toEqual({
      mode: 'move',
      edge: 'end',
    });
  });

  it('moves only that end, keeping the other fixed', () => {
    const start: Selection = { mode: 'move', edge: 'start' };
    expect(tapDay(start, '2026-06-03', period).period).toEqual({
      start: '2026-06-03',
      end: '2026-06-20',
    });
    const end: Selection = { mode: 'move', edge: 'end' };
    expect(tapDay(end, '2026-06-28', period).period).toEqual({
      start: '2026-06-10',
      end: '2026-06-28',
    });
  });

  it('swaps ends when one is moved past the other', () => {
    const start: Selection = { mode: 'move', edge: 'start' };
    expect(tapDay(start, '2026-06-25', period).period).toEqual({
      start: '2026-06-20',
      end: '2026-06-25',
    });
  });

  it('cancels on the same day and never collapses to one day', () => {
    const start: Selection = { mode: 'move', edge: 'start' };
    expect(tapDay(start, '2026-06-10', period)).toEqual({ selection: idle });
    expect(tapDay(start, '2026-06-20', period)).toEqual({ selection: start });
  });
});

describe('previewing while hovering or dragging', () => {
  it('shows the chosen period when idle', () => {
    expect(previewPeriod(idle, period, '2026-06-01')).toEqual(period);
  });

  it('runs from the anchor to the pointer, in either direction', () => {
    const anchor: Selection = { mode: 'anchor', day: '2026-06-05' };
    expect(previewPeriod(anchor, period, '2026-06-01')).toEqual({
      start: '2026-06-01',
      end: '2026-06-05',
    });
    expect(previewPeriod(anchor, period, null)).toEqual({
      start: '2026-06-05',
      end: '2026-06-05',
    });
  });

  it('moves the picked-up end to the pointer', () => {
    const end: Selection = { mode: 'move', edge: 'end' };
    expect(previewPeriod(end, period, '2026-06-15')).toEqual({
      start: '2026-06-10',
      end: '2026-06-15',
    });
  });
});

describe('highlighting', () => {
  it('marks the start, end and days between', () => {
    expect(dayRole('2026-06-10', period)).toBe('start');
    expect(dayRole('2026-06-20', period)).toBe('end');
    expect(dayRole('2026-06-15', period)).toBe('between');
    expect(dayRole('2026-06-21', period)).toBeNull();
  });
});

it('never lets hover hide a chosen day, and only hovers with a mouse', () => {
  const hoverRule = picker.slice(picker.indexOf('@media (hover: hover)'));
  expect(hoverRule).toMatch(
    /^@media \(hover: hover\) \{\s*\.grid button:not\(\.start\):not\(\.end\):not\(\.between\):hover/,
  );
  // Touch drags preview the range: the grid follows the finger.
  expect(picker).toContain('document.elementFromPoint');
  expect(picker).toContain('touch-action: none');
});

it('moves between months across year boundaries', () => {
  expect(shiftMonth('2026-01-01', -1)).toBe('2025-12-01');
  expect(shiftMonth('2026-12-01', 1)).toBe('2027-01-01');
});
