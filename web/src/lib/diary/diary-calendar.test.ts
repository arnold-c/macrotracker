import { expect, it } from 'vitest';
import { centeredWeek, weekOf, monthOf } from './diary-calendar';
import { moveDay } from '../api';
import { arrowDirection } from '../ui/arrow-keys';

it('centers the diary preview and rolls it by one day when navigating', () => {
  expect(centeredWeek('2026-10-01')).toEqual([
    '2026-09-28',
    '2026-09-29',
    '2026-09-30',
    '2026-10-01',
    '2026-10-02',
    '2026-10-03',
    '2026-10-04',
  ]);
  expect(centeredWeek(moveDay('2026-10-01', -1))).toEqual([
    '2026-09-27',
    '2026-09-28',
    '2026-09-29',
    '2026-09-30',
    '2026-10-01',
    '2026-10-02',
    '2026-10-03',
  ]);
});
it.each(['2026-01-01', '2024-02-29', '2026-03-08', '2026-11-01', '2026-10-04'])(
  'keeps %s fourth across calendar boundaries',
  (date) => {
    const days = centeredWeek(date);
    expect(days).toHaveLength(7);
    expect(days[3]).toBe(date);
    expect(new Set(days).size).toBe(7);
    expect(centeredWeek(moveDay(date, 1)).slice(0, 6)).toEqual(days.slice(1));
    expect(centeredWeek(moveDay(date, -1)).slice(1)).toEqual(days.slice(0, 6));
  },
);
it.each([
  ['ArrowLeft', '2026-09-30'],
  ['ArrowRight', '2026-10-02'],
])('moves by one day for %s', (key, expected) => {
  const direction = arrowDirection({
    key,
    defaultPrevented: false,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    target: null,
  });
  expect(moveDay('2026-10-01', direction!)).toBe(expected);
});
it('uses the preferred first day across year boundaries', () => {
  expect(weekOf('2026-01-01', 'monday')).toEqual([
    '2025-12-29',
    '2025-12-30',
    '2025-12-31',
    '2026-01-01',
    '2026-01-02',
    '2026-01-03',
    '2026-01-04',
  ]);
  expect(weekOf('2026-01-04', 'sunday')[0]).toBe('2026-01-04');
  expect(weekOf('2026-01-04', 'monday')[0]).toBe('2025-12-29');
});
it('pads the calendar and includes leap days', () => {
  const month = monthOf('2024-02-15', 'monday');
  expect(month.slice(0, 4)).toEqual([null, null, null, '2024-02-01']);
  expect(month.at(-1)).toBe('2024-02-29');
});
