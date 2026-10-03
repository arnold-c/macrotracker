import { expect, it } from 'vitest';
import chart from './TimeChart.svelte?raw';

it('requires spans from its caller rather than loading report data', () => {
  expect(chart).not.toContain('/programs?');
  expect(chart).not.toContain('fetch(');
  expect(chart).not.toContain('api<');
});

it('does not choose report visits from routes or durable browser storage', () => {
  expect(chart).not.toContain('$app/state');
  expect(chart).not.toContain('getContext');
  expect(chart).not.toContain('localStorage');
});

it('uses zero-aware tick values for desktop and mobile labels', () => {
  expect(chart).toContain('axisTicks(min, max, compact)');
  expect(chart).toContain('{#each verticalTicks as value}');
  expect(chart).toContain('>{Math.round(value)}</text');
  expect(chart).toContain('{#each verticalTicks as value, index}');
  expect(chart).toContain('{inlineValueLabel(value, index)}');
});

it('draws a full-width zero reference only when zero is visible, above shading', () => {
  const reference = chart.slice(
    chart.indexOf('{#if min <= 0 && max >= 0}'),
    chart.indexOf('<!-- Markers are unclipped'),
  );
  expect(reference).toContain('class="zero-reference"');
  expect(reference).toContain('x1={left}');
  expect(reference).toContain('x2={width - right}');
  expect(reference).toContain('y1={y(0)}');
  expect(reference).toContain('y2={y(0)}');
  expect(chart.indexOf('class="zero-reference"')).toBeGreaterThan(
    chart.indexOf('fill-opacity="0.28"'),
  );
});
