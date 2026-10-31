import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  completedWeeks,
  currentProgramReport,
  loadProgramTimeline,
  expenditureProgress,
  weightChange,
  weightProgress,
  type ProgramReport,
} from './progress-summary';
import { moveDay } from '../api';
import type { ExpenditurePoint } from './report-series';

const expenditure = (start: string, weeks: number[]): ExpenditurePoint[] =>
  weeks.flatMap((kcal, index) =>
    Array.from({ length: 7 }, (_, day) => ({
      date: moveDay(start, index * 7 + day),
      kcal,
      updated: true,
      intake_kcal: null,
      lower50: null,
      upper50: null,
      lower80: null,
      upper80: null,
    })),
  );
const report = (): ProgramReport => ({
  summary: {
    id: 'program',
    started_on: '2026-01-05',
    ended_on: null,
    report_end: '2026-01-25',
    duration_days: 21,
    goal: {
      target_weight_kg: 75,
      rate_kg_week: -0.5,
      rate_percent_week: null,
      protein_g_kg: 1.5,
      fat_g_kg: 0.8,
      prior_mean: 2400,
      prior_sd: 480,
    },
    starting_weight_kg: 80,
    ending_weight_kg: 78,
    weight_change_kg: -2,
    starting_expenditure: null,
    ending_expenditure: null,
    expenditure_change: null,
    logged_days: 0,
  },
  expenditure: [],
  weigh_ins: [
    { date: '2026-01-06', kg: 81 },
    { date: '2026-01-24', kg: 78 },
  ],
  trend: Array.from({ length: 21 }, (_, day) => ({
    date: moveDay('2026-01-05', day),
    kg: 80 - day / 7,
  })),
});

afterEach(() => vi.unstubAllGlobals());

describe('current program reports', () => {
  it('shares one page timeline with chart spans and current-summary selection', async () => {
    const active = report();
    const fetcher = vi.fn(async (url: string) =>
      Response.json(url === '/api/v1/programs?date=2026-01-25'
        ? [active.summary]
        : active),
    );
    vi.stubGlobal('fetch', fetcher);
    const spans = await loadProgramTimeline('2026-01-25');
    expect(await currentProgramReport('2026-01-25', spans)).toEqual(active);
    expect(fetcher.mock.calls.map(([url]) => url)).toEqual([
      '/api/v1/programs?date=2026-01-25',
      '/api/v1/programs/program?date=2026-01-25',
    ]);
    expect(await currentProgramReport('2026-01-25', [])).toBeNull();
    expect(fetcher).toHaveBeenCalledTimes(2);
  });

  it('loads the active program detail without choosing an ended program', async () => {
    const active = report();
    const fetcher = vi
      .fn()
      .mockResolvedValueOnce(
        Response.json([
          { ...active.summary, id: 'old', ended_on: '2026-01-04' },
          active.summary,
        ]),
      )
      .mockResolvedValueOnce(Response.json(active));
    vi.stubGlobal('fetch', fetcher);
    expect(await currentProgramReport('2026-01-25')).toEqual(active);
    expect(fetcher.mock.calls[1][0]).toBe(
      '/api/v1/programs/program?date=2026-01-25',
    );
  });
  it('returns no report for an empty timeline', async () => {
    const fetcher = vi.fn().mockResolvedValue(Response.json([]));
    vi.stubGlobal('fetch', fetcher);
    expect(await currentProgramReport('2026-01-25')).toBeNull();
    expect(fetcher).toHaveBeenCalledTimes(1);
  });
});

describe('weight goal progress', () => {
  it('shows independent scale/trend endpoints, changes and signed distance to goal', () => {
    const progress = weightProgress(report(), 'monday');
    expect(progress.scale.first).toEqual({ date: '2026-01-06', kg: 81 });
    expect(progress.scale.current).toEqual({ date: '2026-01-24', kg: 78 });
    expect(progress.scale.change).toBe(-3);
    expect(progress.scale.remaining).toBe(-3);
    expect(progress.trend.change).toBeCloseTo(-20 / 7);
    expect(progress.trend.remaining).toBeCloseTo(75 - (80 - 20 / 7));
    expect(progress.weeklyChange).toBeCloseTo(-1);
  });
  it('excludes partial boundary weeks and honours Sunday vs Monday', () => {
    expect(completedWeeks('2026-01-05', '2026-01-18', 'monday')).toHaveLength(
      2,
    );
    expect(completedWeeks('2026-01-05', '2026-01-18', 'sunday')).toEqual([
      Array.from({ length: 7 }, (_, day) => moveDay('2026-01-11', day)),
    ]);
    const short = report();
    short.summary.report_end = '2026-01-18';
    expect(weightProgress(short, 'monday').weeklyChange).toBeCloseTo(-1);
    expect(weightProgress(short, 'sunday').weeklyChange).toBeNull();
  });
  it('does not fabricate missing weights or targets, and handles gain/overshoot', () => {
    const empty = report();
    empty.weigh_ins = [];
    empty.trend = [];
    empty.summary.goal = null;
    expect(weightProgress(empty, 'monday')).toMatchObject({
      scale: { change: null, remaining: null },
      trend: { change: null, remaining: null },
      weeklyChange: null,
    });
    const gain = report();
    gain.summary.goal!.target_weight_kg = 85;
    expect(weightProgress(gain, 'monday').scale.remaining).toBe(7);
    gain.summary.goal!.target_weight_kg = 79;
    expect(weightProgress(gain, 'monday').scale.remaining).toBe(1);
  });
  it('summarises only a displayed period, without any program target', () => {
    const { weigh_ins: scale, trend } = report();
    const progress = weightChange(
      { scale, trend },
      { start: '2026-01-12', end: '2026-01-30' },
      'monday',
    );
    expect(progress.trend.first).toEqual({ date: '2026-01-12', kg: 79 });
    expect(progress.scale.first).toEqual({ date: '2026-01-24', kg: 78 });
    expect(progress.scale.change).toBe(0);
    expect(progress.trend.current?.date).toBe('2026-01-25');
    expect(progress.trend.remaining).toBeNull();
    expect(progress.weeklyChange).toBeCloseTo(-1);
  });
  it('keeps weights outside the program out of the summary', () => {
    const bounded = report();
    bounded.weigh_ins.unshift({ date: '2026-01-04', kg: 100 });
    bounded.weigh_ins.push({ date: '2026-01-26', kg: 100 });
    expect(weightProgress(bounded, 'monday').scale.change).toBe(-3);
  });
});

describe('weekly expenditure progress', () => {
  it.each([
    [2100, 'Increasing'],
    [1900, 'Decreasing'],
    [2060, 'Flat'],
    [1940, 'Flat'],
    [2000, 'Flat'],
  ] as const)(
    'classifies 2000 → %s as %s with strict 3%% thresholds',
    (current, status) => {
      const result = expenditureProgress(
        expenditure('2026-01-05', [2000, current]),
        '2026-01-05',
        '2026-01-18',
        'monday',
      );
      expect(result.status).toBe(status);
      expect(result.previous).toBe(2000);
      expect(result.current).toBe(current);
    },
  );
  it('uses weekly means, not endpoint changes', () => {
    const points = expenditure('2026-01-05', [2000, 2000]);
    points[13].kcal = 2400;
    expect(
      expenditureProgress(points, '2026-01-05', '2026-01-18', 'monday').status,
    ).toBe('Flat');
  });
  it('ignores the incomplete current week and uses the chosen week start', () => {
    const points = expenditure('2026-01-05', [2000, 2100, 1000]);
    const result = expenditureProgress(
      points,
      '2026-01-05',
      '2026-01-20',
      'monday',
    );
    expect(result.status).toBe('Increasing');
    expect(result.latest?.kcal).toBe(1000);
    expect(result.weeks).toEqual(['2026-01-05', '2026-01-12']);
    expect(
      expenditureProgress(points, '2026-01-05', '2026-01-20', 'sunday').status,
    ).toBe('Insufficient data');
  });
  it('requires two consecutive complete weeks of updated estimates, not priors or carry', () => {
    const points = expenditure('2026-01-05', [2000, 2100, 2200]);
    points[20].updated = false;
    expect(
      expenditureProgress(points, '2026-01-05', '2026-01-25', 'monday').status,
    ).toBe('Insufficient data');
    expect(
      expenditureProgress(
        points.slice(0, 13),
        '2026-01-05',
        '2026-01-18',
        'monday',
      ).status,
    ).toBe('Insufficient data');
    points[20].updated = true;
    points[20].kcal = null;
    expect(
      expenditureProgress(points, '2026-01-05', '2026-01-25', 'monday').status,
    ).toBe('Insufficient data');
  });
  it('does not compare across a program reset or claim evidence when empty', () => {
    expect(
      expenditureProgress(
        expenditure('2026-01-05', [2000, 2100]),
        '2026-01-12',
        '2026-01-18',
        'monday',
      ).status,
    ).toBe('Insufficient data');
    expect(
      expenditureProgress([], '2026-01-05', '2026-01-18', 'monday'),
    ).toMatchObject({
      latest: null,
      percent: null,
      status: 'Insufficient data',
    });
  });
});
