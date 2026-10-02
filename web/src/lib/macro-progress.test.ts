import { describe, expect, it } from 'vitest';
import { macroSeries, type MacroDay } from './macro-progress';

const day = (
  date: string,
  protein: number | null,
  target: number | null,
): MacroDay => ({
  date,
  intake: { protein_g: protein, fat_g: 0, carbohydrate_g: null },
  target: { protein_g: target, fat_g: 60, carbohydrate_g: 250 },
});
describe('macronutrient progress series', () => {
  const days = [
    day('2026-01-01', 110, 100),
    day('2026-01-02', 90, 100),
    day('2026-01-03', null, 100),
    day('2026-01-04', 0, 100),
    day('2026-01-05', 80, null),
  ];
  it('compares raw daily intake and the target on that day', () => {
    const series = macroSeries(days, 'protein_g', false, '#123');
    expect(series).toHaveLength(2);
    expect(series[0].points.map((p) => p.value)).toEqual([
      110,
      90,
      null,
      0,
      80,
    ]);
    expect(series[1].points.map((p) => p.value)).toEqual([
      100,
      100,
      100,
      100,
      null,
    ]);
  });
  it('uses intake minus target and preserves missing data rather than inventing zeros', () => {
    const series = macroSeries(days, 'protein_g', true, '#123');
    expect(series[0]).toMatchObject({ signed: true });
    expect(series[0].points.map((p) => p.value)).toEqual([
      10,
      -10,
      null,
      -100,
      null,
    ]);
  });
  it('leaves empty histories empty in both views', () => {
    for (const balance of [false, true]) {
      expect(
        macroSeries([], 'protein_g', balance, '#123').every(
          (series) => series.points.length === 0,
        ),
      ).toBe(true);
    }
  });
  it('supports zero fat and unknown carbs independently', () => {
    expect(macroSeries(days, 'fat_g', true, '#123')[0].points[0].value).toBe(
      -60,
    );
    expect(
      macroSeries(days, 'carbohydrate_g', false, '#123')[0].points[0].value,
    ).toBeNull();
  });
});
