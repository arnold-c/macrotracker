import { describe, expect, it } from 'vitest';
import { balanceTone, balanceTones, monthWindow } from './calendar-balance';

const day = (
  intake_kcal: number | null,
  target_kcal: number | null = 2000,
) => ({ intake_kcal, target_kcal });

describe('calendar balance tone', () => {
  it('is blue when more than 300 kcal under target', () => {
    expect(balanceTone(day(1699))).toBe('deficit');
  });
  it('is green from 300 under to 50 over', () => {
    expect(balanceTone(day(1700))).toBe('on-target');
    expect(balanceTone(day(2050))).toBe('on-target');
  });
  it('is yellow from just over 50 to 500 over', () => {
    expect(balanceTone(day(2051))).toBe('mild-surplus');
    expect(balanceTone(day(2500))).toBe('mild-surplus');
  });
  it('is red beyond 500 over', () => {
    expect(balanceTone(day(2501))).toBe('surplus');
  });
  it('has no tone when intake or target is unknown', () => {
    expect(balanceTone(day(null))).toBeUndefined();
    expect(balanceTone(day(1800, null))).toBeUndefined();
  });
  it('windows a day to the previous, current and next month', () => {
    expect(monthWindow('2026-03-15')).toEqual(['2026-02-01', '2026-04-30']);
    expect(monthWindow('2026-01-05')).toEqual(['2025-12-01', '2026-02-28']);
  });
  it('maps dates to tones, skipping unknown days', () => {
    expect(
      balanceTones([
        { date: '2026-01-01', ...day(2600) },
        { date: '2026-01-02', ...day(null) },
      ]),
    ).toEqual({ '2026-01-01': 'surplus' });
  });
});
