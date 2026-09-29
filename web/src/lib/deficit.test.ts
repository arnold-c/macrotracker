import { describe, expect, it } from 'vitest';
import { deficitPoints, splitEstimate } from './deficit';

describe('calorie balance', () => {
  const day = { date: '2026-01-01', kcal: 2200, lower50: 2100, upper50: 2300,
    lower80: 2000, upper80: 2400, updated: true, intake_kcal: 1800 };
  it('subtracts expenditure and reverses interval bounds', () => {
    expect(deficitPoints([day])[0]).toMatchObject({ value: -400,
      band50: { lower: -500, upper: -300 }, band80: { lower: -600, upper: -200 } });
  });
  it('does not mistake missing intake or estimates for zero', () => {
    expect(deficitPoints([{ ...day, intake_kcal: null }, { ...day, kcal: null }]).map(p => p.value)).toEqual([null, null]);
    expect(deficitPoints([{ ...day, intake_kcal: null }])[0].band80.lower).toBeNull();
  });
  it('keeps sparse estimates dashed and breaks on days without intake', () => {
    const points = deficitPoints([day, { ...day, date: '2026-01-02', updated: false },
      { ...day, date: '2026-01-03', updated: false, intake_kcal: null }]);
    expect(splitEstimate(points).sparse.map(p => p.value)).toEqual([-400, -400, null]);
  });
});
