import { describe, expect, it } from 'vitest';
import { calorieColor, diaryProgress, diaryTotals } from './diary-totals';
import type { TodaySummary } from '../api';
import { toneColors } from './calendar-balance';

const summary: TodaySummary = {
  date: '2026-09-29',
  trend_kg: null,
  diary: {
    entry_count: 1,
    logged: true,
    incomplete: false,
    nutrients: [
      { key: 'energy', amount: 2100 },
      { key: 'protein', amount: 90 },
    ],
  },
  target: { calories: 2000, protein_g: 120, carbohydrate_g: 250, fat_g: 60 },
};

describe('diary totals', () => {
  it('shows remaining targets and preserves negative amounts when exceeded', () => {
    expect(diaryTotals(summary, 'remaining')).toEqual([-100, 30, 250, 60]);
  });
  it('shows consumed nutrients independently of targets', () => {
    expect(diaryTotals({ ...summary, target: null }, 'consumed')).toEqual([
      2100, 90, 0, 0,
    ]);
  });
  it('does not invent remaining amounts without targets', () => {
    expect(diaryTotals({ ...summary, target: null }, 'remaining')).toEqual([
      undefined,
      undefined,
      undefined,
      undefined,
    ]);
  });
  it('reports fraction of each target consumed, allowing overshoot', () => {
    expect(diaryProgress(summary)).toEqual([1.05, 0.75, 0, 0]);
  });
  it('has no progress without targets', () => {
    expect(diaryProgress({ ...summary, target: null })).toEqual([
      undefined,
      undefined,
      undefined,
      undefined,
    ]);
  });
  it('colours calories with the calendar bands', () => {
    const eaten = (kcal: number) => ({
      ...summary,
      diary: { ...summary.diary, nutrients: [{ key: 'energy', amount: kcal }] },
    });
    expect(calorieColor(eaten(1000))).toBe(toneColors.deficit);
    expect(calorieColor(eaten(1900))).toBe(toneColors['on-target']);
    expect(calorieColor(eaten(2300))).toBe(toneColors['mild-surplus']);
    expect(calorieColor(eaten(2600))).toBe(toneColors.surplus);
  });
  it('has no calorie colour without a target', () => {
    expect(calorieColor({ ...summary, target: null })).toBeUndefined();
  });
  it('shows full targets for an empty day', () => {
    expect(
      diaryTotals(
        { ...summary, diary: { ...summary.diary, nutrients: [] } },
        'remaining',
      ),
    ).toEqual([2000, 120, 250, 60]);
  });
});
