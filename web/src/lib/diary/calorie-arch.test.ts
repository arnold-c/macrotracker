import { expect, it } from 'vitest';
import diary from '../../routes/diary/+page.svelte?raw';
// The browser project's types omit Node; Vitest provides this test-only API.
// @ts-expect-error Node type declarations are not installed in this project.
import { readFileSync } from 'node:fs';

const styles = readFileSync(new URL('../../app.css', import.meta.url), 'utf8');

it('shows the calorie figure without a box, sized so the arch never covers it', () => {
  const box = styles.match(/\n\.arch-box \{([^}]+)\}/)?.[1] ?? '';
  expect(box).not.toMatch(/background|border|box-shadow/);
  const number = styles.match(/\n\.arch-centre \.hero-number \{([^}]+)\}/)?.[1];
  expect(number).toContain('var(--chars');
  expect(diary).toContain('style:--chars={show(dailyValues[0]).length}');
});
