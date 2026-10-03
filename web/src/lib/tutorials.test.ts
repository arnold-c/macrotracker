import { expect, it } from 'vitest';
import tutorials from '../routes/tutorials/+page.svelte?raw';
import navigation from './ui/NavMenu.svelte?raw';

it('exposes separate instructional pages from the sidebar', () => {
  expect(navigation).toContain('href="/tutorials"');
  for (const topic of ['diary', 'foods', 'programs']) {
    expect(tutorials).toContain(`href="/tutorials/${topic}"`);
    expect(tutorials).toContain(`topic === '${topic}'`);
  }
});
it('retains queue ownership, copy timing and check-in instructions in help', () => {
  const content = tutorials.replace(/\s+/g, ' ');
  expect(content).toContain('stay in this browser tab');
  expect(content).toContain("preserve each item's original time");
  expect(content).toContain('evidence through yesterday');
  expect(content).toContain('recent weigh-ins recorded this week');
  expect(content).toContain("without changing earlier programs' targets");
});
