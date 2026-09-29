import { expect, it } from 'vitest';
import { weekOf, monthOf } from './diary-calendar';
it('uses the preferred first day across year boundaries', () => {
  expect(weekOf('2026-01-01', 'monday')).toEqual(['2025-12-29', '2025-12-30', '2025-12-31', '2026-01-01', '2026-01-02', '2026-01-03', '2026-01-04']);
  expect(weekOf('2026-01-04', 'sunday')[0]).toBe('2026-01-04');
  expect(weekOf('2026-01-04', 'monday')[0]).toBe('2025-12-29');
});
it('pads the calendar and includes leap days', () => {
  const month = monthOf('2024-02-15', 'monday');
  expect(month.slice(0, 4)).toEqual([null, null, null, '2024-02-01']);
  expect(month.at(-1)).toBe('2024-02-29');
});
