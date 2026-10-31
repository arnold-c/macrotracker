import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  checkInDue,
  checkInHistory,
  decideWeeklyTargets,
  describeChange,
  macroChanges,
  previewWeeklyTargets,
  weeklyReview,
} from './weekly-check-in';
import programDashboard from './ProgramDashboard.svelte?raw';
import checkInPage from '../../routes/check-in/+page.svelte?raw';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});
import type { CheckInTarget } from './weekly-check-in';
import type { ProgramReport } from './progress-summary';

const target = (week_start: string, source = 'weekly'): CheckInTarget => ({
  week_start,
  source,
  calories: 2000,
  protein_g: 100,
  fat_g: 60,
  carbohydrate_g: 265,
});
describe('weekly check-in', () => {
  it('honors the configured week start and only dismisses confirmed targets', () => {
    expect(checkInDue('2026-06-07', 'sunday', target('2026-06-01'))).toBe(true);
    expect(checkInDue('2026-06-07', 'monday', target('2026-06-01'))).toBe(
      false,
    );
    expect(checkInDue('2026-06-07', 'sunday', target('2026-06-07'))).toBe(
      false,
    );
    expect(
      checkInDue('2026-06-07', 'sunday', target('2026-06-07', 'inferred')),
    ).toBe(true);
    expect(checkInDue('2026-06-07', 'sunday', null)).toBe(true);
  });
  it('previews, then accepts or rejects, using the local calculation date', async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 9, 2, 12));
    const fetch = vi.fn(
      async (_url: string, _init?: RequestInit) =>
        new Response(JSON.stringify(target('2026-09-28')), { status: 200 }),
    );
    vi.stubGlobal('fetch', fetch);
    await previewWeeklyTargets('2026-09-28');
    const saved = await decideWeeklyTargets('2026-09-28', 'rejected');
    await checkInHistory();
    expect(saved.week_start).toBe('2026-09-28');
    expect(fetch.mock.calls.map((call) => call[0])).toEqual([
      '/api/v1/check-ins/2026-09-28?as_of=2026-10-02&today=2026-10-02',
      '/api/v1/check-ins/2026-09-28?as_of=2026-10-02&decision=rejected&today=2026-10-02',
      '/api/v1/check-ins',
    ]);
    expect(fetch.mock.calls[0][1]?.method).toBeUndefined();
    expect(fetch.mock.calls[1][1]?.method).toBe('POST');
    expect(programDashboard).toContain('href="/check-in"');
    expect(checkInPage).toContain('previewWeeklyTargets(week, calculatedOn)');
    expect(checkInPage).toContain(
      'decideWeeklyTargets(week, decision, calculatedOn)',
    );
    expect(checkInPage).toContain("decide('rejected')");
    expect(checkInPage).toContain('currentProgramReport(today)');
  });
  it('describes a suggestion relative to the targets it would replace', () => {
    const previous = target('2026-09-21');
    const suggested = { ...previous, calories: 2120.4, fat_g: 59.6 };
    expect(macroChanges(suggested, previous).map(describeChange)).toEqual([
      'Calories +120 kcal (2000 to 2120)',
      'Protein unchanged (100 g)',
      'Carbs unchanged (265 g)',
      // Changes compare the amounts as displayed.
      'Fat unchanged (60 g)',
    ]);
    const lower = { ...previous, protein_g: 92 };
    expect(describeChange(macroChanges(lower, previous)[1])).toBe(
      'Protein \u22128 g (100 to 92)',
    );
  });
  it('reviews the current program through yesterday when confirming mid-week', () => {
    const report = {
      expenditure: [
        { date: '2026-09-30', kcal: 2500 },
        { date: '2026-10-01', kcal: 2500 },
        { date: '2026-10-02', kcal: 4000 },
      ],
      trend: [
        { date: '2026-10-01', kg: 80 },
        { date: '2026-10-02', kg: 100 },
      ],
    } as ProgramReport;
    const review = weeklyReview(report, '2026-09-28', '2026-10-02');
    expect(review.expenditure.current).toBe(2500);
    expect(review.weight.current).toBe(80);
    expect(review.expenditure.previous).toBeNull();
    expect(review.expenditure.direction).toBe('Not enough history');
  });
  it('shows the confirmed starting prior when a new program starts today', () => {
    const report = {
      summary: { started_on: '2026-10-02', goal: { prior_mean: 2500 } },
      expenditure: [],
      trend: [],
    } as unknown as ProgramReport;
    expect(
      weeklyReview(report, '2026-09-28', '2026-10-02').expenditure.current,
    ).toBe(2500);
  });
  it('compares estimates through the day before check-in, not later data', () => {
    const report = {
      expenditure: [
        { date: '2026-05-30', kcal: 2400 },
        { date: '2026-06-06', kcal: 2500 },
        { date: '2026-06-07', kcal: 3000 },
      ],
      trend: [
        { date: '2026-05-30', kg: 80 },
        { date: '2026-06-06', kg: 79.5 },
      ],
    } as ProgramReport;
    expect(weeklyReview(report, '2026-06-07').expenditure.direction).toBe('Up');
    expect(weeklyReview(report, '2026-06-07').weight.change).toBe(-0.5);
    expect(weeklyReview(null, '2026-06-07').weight.direction).toBe(
      'Not enough history',
    );
  });
});
