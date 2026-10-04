import { describe, expect, it } from 'vitest';
import { moveDay } from '../api';
import type { ProgramReport } from './progress-summary';
import { targetProjection } from './target-projection';

function report(slope = -0.1, target = 78): ProgramReport {
  return {
    summary: {
      id: 'program',
      started_on: '2026-01-01',
      ended_on: null,
      report_end: '2026-01-14',
      duration_days: 14,
      goal: {
        target_weight_kg: target,
        rate_kg_week: -5,
        rate_percent_week: null,
        protein_g_kg: 1.5,
        fat_g_kg: 0.8,
        prior_mean: 2400,
        prior_sd: 480,
      },
      starting_weight_kg: 80,
      ending_weight_kg: null,
      weight_change_kg: null,
      starting_expenditure: null,
      ending_expenditure: null,
      expenditure_change: null,
      logged_days: 0,
    },
    expenditure: [],
    weigh_ins: [],
    trend: Array.from({ length: 14 }, (_, day) => ({
      date: moveDay('2026-01-01', day),
      kg: 80 + day * slope,
    })),
  };
}

describe('target date projection', () => {
  it('projects loss from the observed trend, not the configured rate', () => {
    expect(targetProjection(report()).date).toBe('2026-01-21');
  });
  it('projects gain and crosses month boundaries', () => {
    expect(targetProjection(report(0.1, 84)).date).toBe('2026-02-10');
  });
  it('does not substitute scale measurements for a missing trend', () => {
    const data = report();
    data.trend = [];
    data.weigh_ins = [{ date: '2026-01-14', kg: 79 }];
    expect(targetProjection(data)).toMatchObject({
      date: null,
      reason: 'Insufficient recent trend data.',
    });
  });
  it('requires sufficient span and recent estimates', () => {
    const data = report();
    data.trend = data.trend.slice(-7);
    expect(targetProjection(data).date).toBeNull();
    data.trend = report().trend;
    data.summary.report_end = '2026-02-01';
    expect(targetProjection(data).date).toBeNull();
  });
  it('handles flat, wrong-direction and reached targets explicitly', () => {
    expect(targetProjection(report(0)).reason).toContain('flat');
    expect(targetProjection(report(0.1)).reason).toContain('away');
    expect(targetProjection(report(-0.1, 79)).reason).toContain('reached');
    expect(targetProjection(report(0.1, 81)).reason).toContain('reached');
  });
  it('does not use evidence outside the program or report interval', () => {
    const data = report();
    data.trend.unshift({ date: '2025-12-31', kg: 20 });
    data.trend.push({ date: '2026-01-15', kg: 20 });
    expect(targetProjection(data).date).toBe('2026-01-21');
  });
  it('allows targets to be edited without changing inference', () => {
    const data = report();
    data.summary.goal!.target_weight_kg = null;
    expect(targetProjection(data).reason).toContain('Set a target');
    data.summary.goal!.target_weight_kg = 77;
    expect(targetProjection(data).date).toBe('2026-01-31');
  });
});
