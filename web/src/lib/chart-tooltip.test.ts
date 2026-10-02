import { describe, expect, it } from 'vitest';
import { formatValue, tooltipRows } from './chart-tooltip';

const date = '2026-01-02';
describe('chart tooltip', () => {
  it('merges solid and dashed parts of one estimate into one row', () => {
    const rows = tooltipRows(
      [
        {
          label: 'Inferred',
          hoverLabel: 'Inferred expenditure',
          color: 'o',
          points: [{ date, value: null }],
        },
        {
          label: 'Carried',
          hoverLabel: 'Inferred expenditure',
          color: 'o',
          points: [{ date, value: 2300 }],
        },
      ],
      date,
    );
    expect(rows).toEqual([
      { label: 'Inferred expenditure', color: 'o', value: 2300, signed: false },
    ]);
  });

  it('shows the inferred value of a step, not its carried corner', () => {
    const rows = tooltipRows(
      [
        {
          label: 'E',
          color: 'o',
          points: [
            { date, value: 2000 },
            { date, value: 2300 },
          ],
        },
      ],
      date,
    );
    expect(rows[0].value).toBe(2300);
  });

  it('keeps missing values as blanks unless the row is optional', () => {
    const rows = tooltipRows(
      [
        { label: 'Logged calories', color: 'p', points: [] },
        {
          label: 'MacroFactor',
          color: 'b',
          optional: true,
          points: [{ date, value: null }],
        },
      ],
      date,
    );
    expect(rows.map((r) => [r.label, r.value])).toEqual([
      ['Logged calories', null],
    ]);
  });

  it('formats kcal as whole numbers and signs balances', () => {
    expect(formatValue(2301.6, 'kcal')).toBe('2302 kcal');
    expect(formatValue(80.04, 'kg')).toBe('80.0 kg');
    expect(formatValue(-412, 'kcal', true)).toBe('\u2212412 kcal');
    expect(formatValue(250, 'kcal', true)).toBe('+250 kcal');
    expect(formatValue(-0.2, 'kcal', true)).toBe('0 kcal');
  });
});
