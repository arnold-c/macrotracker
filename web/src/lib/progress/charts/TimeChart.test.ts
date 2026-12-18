import { expect, it } from 'vitest';
import chart from './TimeChart.svelte?raw';
import { chartRanges } from './chart-ranges';
// The browser project's types omit Node; Vitest provides this test-only API.
// @ts-expect-error Node type declarations are not installed in this project.
import { readFileSync } from 'node:fs';

const styles = readFileSync(
  new URL('../../../app.css', import.meta.url),
  'utf8',
);

it('offers every preset, including All time, on one unwrapped line', () => {
  expect(chartRanges).toContain('All time');
  expect(chart).toContain('{#each ranges as option}');
  const presets = styles.match(/\n\.range-presets \{([^}]+)\}/)?.[1];
  expect(presets).toContain('flex-wrap: nowrap');
});

it('picks start and end dates together from one calendar control', () => {
  const picker = chart.slice(
    chart.indexOf('<details class="date-picker"'),
    chart.indexOf('</details>'),
  );
  expect(picker).toContain('<CalendarRange');
  expect(picker).toContain('setStart(event.currentTarget.value)');
  expect(picker).toContain('setEnd(event.currentTarget.value)');
});

it('greys out the Today jump when the chart already ends there', () => {
  expect(chart).toContain('class="today-button"');
  expect(chart).toContain('disabled={end >= latest}');
  expect(chart).toContain('onclick={() => setEnd(latest, true)}');
});

it('hides the Earlier/Later buttons on phones', () => {
  expect(chart).toContain('class="range-controls chart-step"');
  const rule = styles.indexOf('.chart-step {');
  const before = styles.slice(0, rule);
  expect(before.slice(before.lastIndexOf('@media'))).toMatch(
    /^@media \(max-width: 899\.98px\) \{\s*$/,
  );
  expect(styles.slice(rule)).toMatch(/^\.chart-step \{\s*display: none;/);
});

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
