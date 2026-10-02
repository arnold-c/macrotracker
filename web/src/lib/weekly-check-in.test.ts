import { describe, expect, it } from 'vitest';
import { checkInDue, weeklyReview } from './weekly-check-in';
import type { CheckInTarget } from './weekly-check-in';
import type { ProgramReport } from './progress-summary';

const target = (week_start: string, source = 'weekly'): CheckInTarget => ({ week_start, source, calories: 2000, protein_g: 100, fat_g: 60, carbohydrate_g: 265 });
describe('weekly check-in', () => {
  it('honors the configured week start and only dismisses confirmed targets', () => {
    expect(checkInDue('2026-06-07', 'sunday', target('2026-06-01'))).toBe(true);
    expect(checkInDue('2026-06-07', 'monday', target('2026-06-01'))).toBe(false);
    expect(checkInDue('2026-06-07', 'sunday', target('2026-06-07'))).toBe(false);
    expect(checkInDue('2026-06-07', 'sunday', target('2026-06-07', 'inferred'))).toBe(true);
    expect(checkInDue('2026-06-07', 'sunday', null)).toBe(true);
  });
  it('compares estimates through the day before check-in, not later data', () => {
    const report = { expenditure: [{ date: '2026-05-30', kcal: 2400 }, { date: '2026-06-06', kcal: 2500 }, { date: '2026-06-07', kcal: 3000 }], trend: [{ date: '2026-05-30', kg: 80 }, { date: '2026-06-06', kg: 79.5 }] } as ProgramReport;
    expect(weeklyReview(report, '2026-06-07').expenditure.direction).toBe('Up');
    expect(weeklyReview(report, '2026-06-07').weight.change).toBe(-0.5);
    expect(weeklyReview(null, '2026-06-07').weight.direction).toBe('Not enough history');
  });
});
