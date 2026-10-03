import { expect, it } from 'vitest';
import { programColor, visiblePrograms } from './programs';
const programs = [
  {
    id: 'default',
    started_on: '2026-01-01',
    ended_on: '2026-01-15',
    report_end: '2026-01-15',
  },
  {
    id: 'next',
    started_on: '2026-01-16',
    ended_on: null,
    report_end: '2026-02-01',
  },
];
it('clips program bars to the plot without changing their true date labels', () => {
  const bars = visiblePrograms(programs, '2026-01-10', '2026-01-20');
  expect(bars.map((p) => [p.from, p.until])).toEqual([
    ['2026-01-10', '2026-01-15'],
    ['2026-01-16', '2026-01-20'],
  ]);
  expect(bars[0].started_on).toBe('2026-01-01');
  expect(bars[1].color).toBe(programColor('next'));
  expect(visiblePrograms(programs, '2026-01-16', '2026-01-16')).toHaveLength(1);
  expect(visiblePrograms(programs, '2025-01-01', '2025-12-31')).toEqual([]);
});
it('keeps canonical historical and ongoing dates without display-only placeholders', () => {
  const history = [
    {
      id: 'legacy',
      started_on: '2024-08-14',
      ended_on: '2026-09-28',
      report_end: '2026-09-28',
    },
    {
      id: 'ongoing',
      started_on: '2026-09-29',
      ended_on: null,
      report_end: '2026-10-01',
    },
  ];
  const bars = visiblePrograms(history, '2026-09-01', '2026-10-01');
  expect(bars).toHaveLength(2);
  expect(bars.map((p) => [p.started_on, p.ended_on])).toEqual([
    ['2024-08-14', '2026-09-28'],
    ['2026-09-29', null],
  ]);
  expect(bars.map((p) => [p.from, p.until])).toEqual([
    ['2026-09-01', '2026-09-28'],
    ['2026-09-29', '2026-10-01'],
  ]);
});
it('uses consistent colours on main and individual program charts', () => {
  expect(visiblePrograms(programs, '2026-01-01', '2026-02-01')[1].color).toBe(
    visiblePrograms([programs[1]], '2026-01-16', '2026-02-01')[0].color,
  );
});
