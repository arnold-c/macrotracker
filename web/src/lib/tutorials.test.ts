import { expect, it } from 'vitest';
import tutorials from '../routes/tutorials/+page.svelte?raw';
import navigation from './NavMenu.svelte?raw';

it('exposes separate instructional pages from the sidebar', () => {
  expect(navigation).toContain('href="/tutorials"');
  for (const topic of ['diary', 'foods', 'programs']) {
    expect(tutorials).toContain(`href="/tutorials/${topic}"`);
    expect(tutorials).toContain(`topic === '${topic}'`);
  }
});
it('retains queue ownership, copy timing and check-in instructions in help', () => {
  expect(tutorials).toContain('stay in this browser tab');
  expect(tutorials).toContain("preserve each item's original time");
  expect(tutorials).toContain('evidence through yesterday');
  expect(tutorials).toContain('recent weigh-ins recorded this week');
  expect(tutorials).toContain("without changing earlier programs' targets");
});
