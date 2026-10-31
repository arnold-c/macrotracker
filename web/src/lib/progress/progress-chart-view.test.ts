import { expect, it } from 'vitest';
import {
  enterProgressReports,
  isProgressOverview,
  isProgressReport,
  type ProgressChartSession,
} from './progress-chart-view';
import layout from '../../routes/+layout.svelte?raw';

const visit = (): ProgressChartSession => ({
  view: {
    range: '6M',
    selectedEnd: '2026-09-01',
    offset: 20,
    customWindow: { start: 100, end: 200 },
  },
});

it('keeps range, end date, zoom and scrolling between all progress reports', () => {
  const session = visit();
  const saved = session.view;
  for (const to of [
    '/expenditure',
    '/balance',
    '/macros',
    '/progress',
    '/weight',
  ]) {
    enterProgressReports(session, '/weight', to);
    expect(session.view).toBe(saved);
  }
});

it('resets on entry from outside the section, including a return visit', () => {
  const session = visit();
  enterProgressReports(session, '/weight', '/diary');
  enterProgressReports(session, '/diary', '/progress');
  expect(session.view).toBeNull();
  for (const from of ['/goals', '/programs/123', '/settings', '']) {
    const next = visit();
    enterProgressReports(next, from, '/weight');
    expect(next.view).toBeNull();
  }
});

it('recognizes report routes but excludes program dashboards and other sections', () => {
  expect(isProgressReport('/macros/')).toBe(true);
  expect(isProgressReport('/programs/123')).toBe(false);
  expect(isProgressReport('/diary')).toBe(false);
  expect(isProgressOverview('/')).toBe(true);
  expect(isProgressOverview('/progress/')).toBe(true);
  expect(isProgressOverview('')).toBe(false);
  expect(isProgressOverview('/weight')).toBe(false);
  expect(layout).toContain('setContext(progressChartViewKey, chartSession)');
  expect(layout).toContain('beforeNavigate(');
  expect(layout).toMatch(/enterProgressReports\(\s*chartSession/);
});
