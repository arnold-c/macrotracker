import { describe, expect, it } from 'vitest';
import { calorieTone, diaryProgress, diaryTotals } from './diary-totals';
import type { TodaySummary } from './api';

const summary: TodaySummary = {
  date: '2026-09-29', trend_kg: null,
  diary: { entry_count: 1, logged: true, incomplete: false,
    nutrients: [{ key: 'energy', amount: 2100 }, { key: 'protein', amount: 90 }] },
  target: { calories: 2000, protein_g: 120, carbohydrate_g: 250, fat_g: 60 }
};

describe('diary totals', () => {
  it('shows remaining targets and preserves negative amounts when exceeded', () => {
    expect(diaryTotals(summary, 'remaining')).toEqual([-100, 30, 250, 60]);
  });
  it('shows consumed nutrients independently of targets', () => {
    expect(diaryTotals({ ...summary, target: null }, 'consumed')).toEqual([2100, 90, 0, 0]);
  });
  it('does not invent remaining amounts without targets', () => {
    expect(diaryTotals({ ...summary, target: null }, 'remaining')).toEqual([undefined, undefined, undefined, undefined]);
  });
  it('reports fraction of each target consumed, allowing overshoot', () => {
    expect(diaryProgress(summary)).toEqual([1.05, 0.75, 0, 0]);
  });
  it('has no progress without targets', () => {
    expect(diaryProgress({ ...summary, target: null })).toEqual([undefined, undefined, undefined, undefined]);
  });
  it('has no calorie tone until within 500 kcal of the target', () => {
    expect(calorieTone(501)).toBeUndefined();
    expect(calorieTone(500)).toBe('hsl(45 85% 58%)');
  });
  it('darkens yellow as the target nears', () => {
    expect(calorieTone(1)).toBe('hsl(45 85% 38%)');
    expect(calorieTone(0)).toBe('hsl(45 85% 38%)');
  });
  it('turns burgundy over target and darkens every 50 kcal, capped', () => {
    expect(calorieTone(-1)).toBe('hsl(350 62% 40%)');
    expect(calorieTone(-49)).toBe('hsl(350 62% 40%)');
    expect(calorieTone(-50)).toBe('hsl(350 62% 37.5%)');
    expect(calorieTone(-5000)).toBe('hsl(350 62% 15%)');
  });
  it('shows full targets for an empty day', () => {
    expect(diaryTotals({ ...summary, diary: { ...summary.diary, nutrients: [] } }, 'remaining'))
      .toEqual([2000, 120, 250, 60]);
  });
});
