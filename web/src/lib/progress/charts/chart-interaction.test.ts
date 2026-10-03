import { expect, it } from 'vitest';
import { initialChartView } from './chart-interaction.svelte';

it('uses explicit report or bounded-program defaults without route knowledge', () => {
  expect(initialChartView('2026-10-03', '3M')).toEqual({
    range: '3M', selectedEnd: '2026-10-03', customWindow: null, offset: 0,
  });
  expect(initialChartView('2026-10-03', 'All time').range).toBe('All time');
});
it('restores the caller-selected visit without resetting reviewed windows', () => {
  const saved = {
    range: 'Custom' as const, selectedEnd: '2026-09-01',
    customWindow: { start: 100, end: 200 }, offset: 20,
  };
  expect(initialChartView('2026-10-03', '3M', saved)).toEqual(saved);
  expect(saved.range).toBe('Custom');
  expect(initialChartView('2026-10-03', '3M', null).range).toBe('3M');
});
