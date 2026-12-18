import { describe, expect, it } from 'vitest';
import { dayRole, pickDay, shiftMonth } from './date-range';

describe('picking a period in one calendar', () => {
  it('anchors the first click and completes on the second', () => {
    const first = pickDay(null, '2026-06-10');
    expect(first).toEqual({ anchor: '2026-06-10' });
    expect(pickDay(first.anchor, '2026-06-20')).toEqual({
      anchor: null,
      period: { start: '2026-06-10', end: '2026-06-20' },
    });
  });

  it('accepts the end before the start, and cancels on the same day', () => {
    expect(pickDay('2026-06-20', '2026-06-10').period).toEqual({
      start: '2026-06-10',
      end: '2026-06-20',
    });
    expect(pickDay('2026-06-10', '2026-06-10')).toEqual({ anchor: null });
  });
});

describe('highlighting', () => {
  it('marks the start, end and days between, in either direction', () => {
    expect(dayRole('2026-06-10', '2026-06-10', '2026-06-20')).toBe('start');
    expect(dayRole('2026-06-20', '2026-06-10', '2026-06-20')).toBe('end');
    expect(dayRole('2026-06-15', '2026-06-20', '2026-06-10')).toBe('between');
    expect(dayRole('2026-06-21', '2026-06-10', '2026-06-20')).toBeNull();
  });
});

it('moves between months across year boundaries', () => {
  expect(shiftMonth('2026-01-01', -1)).toBe('2025-12-01');
  expect(shiftMonth('2026-12-01', 1)).toBe('2027-01-01');
});
