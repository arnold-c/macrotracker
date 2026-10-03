import { expect, it, vi, afterEach } from 'vitest';
import { render } from 'svelte/server';
import AiCredentials from './AiCredentials.svelte';

afterEach(() => vi.unstubAllGlobals());

it('renders credential review without server-render-time provider or metadata requests', () => {
  const fetch = vi.fn();
  vi.stubGlobal('fetch', fetch);
  const { body } = render(AiCredentials);
  expect(body).toContain('Administrator · AI credentials');
  expect(body).toContain('type="password"');
  expect(body).toContain('autocomplete="off"');
  expect(body).toContain('Add credential');
  expect(body).toContain('No credentials added yet.');
  expect(fetch).not.toHaveBeenCalled();
});
