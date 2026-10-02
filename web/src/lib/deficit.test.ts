import { describe, expect, it } from 'vitest';
import { carrySteps, deficitPoints, splitEstimate } from './deficit';

describe('calorie balance', () => {
  const day = {
    date: '2026-01-01',
    kcal: 2200,
    lower50: 2100,
    upper50: 2300,
    lower80: 2000,
    upper80: 2400,
    updated: true,
    intake_kcal: 1800,
  };
  it('subtracts expenditure and reverses interval bounds', () => {
    expect(deficitPoints([day])[0]).toMatchObject({
      value: -400,
      band50: { lower: -500, upper: -300 },
      band80: { lower: -600, upper: -200 },
    });
  });
  it('does not mistake missing intake or estimates for zero', () => {
    expect(
      deficitPoints([
        { ...day, intake_kcal: null },
        { ...day, kcal: null },
      ]).map((p) => p.value),
    ).toEqual([null, null]);
    expect(
      deficitPoints([{ ...day, intake_kcal: null }])[0].band80.lower,
    ).toBeNull();
  });
  it('keeps sparse estimates dashed and breaks on days without intake', () => {
    const points = deficitPoints([
      day,
      { ...day, date: '2026-01-02', updated: false },
      { ...day, date: '2026-01-03', updated: false, intake_kcal: null },
    ]);
    expect(splitEstimate(points).sparse.map((p) => p.value)).toEqual([
      -400,
      -400,
      null,
    ]);
  });
  it('draws carried runs only dashed and joins them to both inferred neighbours', () => {
    const updated = [true, false, false, false, true];
    const { solid, sparse } = splitEstimate(
      updated.map((u, i) => ({ date: `d${i}`, value: i, updated: u })),
    );
    expect(solid.map((p) => p.value)).toEqual([0, null, null, 3, 4]);
    expect(sparse.map((p) => p.value)).toEqual([0, 1, 2, 3, null]);
  });
  it('holds a carried estimate until the next inferred day, then steps', () => {
    const days = [
      { ...day, updated: false, kcal: 2000, upper80: 2500 },
      { ...day, date: '2026-01-02', kcal: 2300, upper80: 2400 },
    ];
    const stepped = carrySteps(days);
    expect(stepped.map((p) => [p.date, p.kcal, p.upper80, p.updated])).toEqual([
      ['2026-01-01', 2000, 2500, false],
      ['2026-01-02', 2000, 2500, false],
      ['2026-01-02', 2300, 2400, true],
    ]);
    const { solid, sparse } = splitEstimate(
      stepped.map((p) => ({ date: p.date, value: p.kcal, updated: p.updated })),
    );
    expect(sparse.map((p) => p.value)).toEqual([2000, 2000, null]);
    expect(solid.map((p) => p.value)).toEqual([null, 2000, 2300]);
  });
  it('does not step between inferred days or from unknown estimates', () => {
    expect(carrySteps([day, { ...day, date: '2026-01-02' }])).toHaveLength(2);
    expect(
      carrySteps([{ ...day, updated: false, kcal: null }, day]),
    ).toHaveLength(2);
  });
});
