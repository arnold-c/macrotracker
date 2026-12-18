import { expect, it } from 'vitest';
import header from './AppHeader.svelte?raw';

const pages = import.meta.glob('../../routes/**/*.svelte', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;
const components = import.meta.glob('../**/*.svelte', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

it('shows the light/dark toggle only in Settings', () => {
  expect(header).toContain('themeToggle = false');
  expect(header).toContain('{#if themeToggle}<ThemeToggle />{/if}');
  const asking = Object.entries({ ...pages, ...components })
    .filter(([, source]) => /<AppHeader[^>]*\bthemeToggle\b/.test(source))
    .map(([path]) => path);
  expect(asking).toEqual(['../../routes/settings/+page.svelte']);
});
