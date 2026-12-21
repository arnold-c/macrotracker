import { afterEach, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import { authentication } from './auth';
import Settings from '../../routes/settings/+page.svelte';

const state = vi.hoisted(() => ({
  page: { url: new URL('https://tracker.test/settings/user') },
}));
vi.mock('$app/state', () => state);
afterEach(() => {
  vi.unstubAllGlobals();
  authentication.set({ ready: false, account: null, error: '' });
});
function view(path: string, is_admin: boolean) {
  state.page.url = new URL(path, 'https://tracker.test');
  authentication.set({ ready: true, error: '', account: {
    user_id: 'test-owner', username: 'user', is_admin, must_change_password: false,
  } });
  return render(Settings).body;
}

it.each(['/admin/ai', '/settings/ai', '/admin/restore', '/admin/accounts', '/admin/tandoor'])(
  'does not mount administrative views for an ordinary account: %s', (path) => {
    const fetch = vi.fn();
    vi.stubGlobal('fetch', fetch);
    const body = view(path, false);
    expect(body).toContain('Administrator access is required.');
    expect(body).not.toContain('aria-label="AI credentials"');
    expect(body).not.toContain('Check backup');
    expect(body).not.toContain('Create account');
    expect(body).not.toContain('Tandoor on private networks');
    expect(fetch).not.toHaveBeenCalled();
  },
);
it('separates personal Tandoor settings from the administrator host list', () => {
  let body = view('/admin/tandoor', true);
  expect(body).toContain('Tandoor on private networks');
  expect(body).not.toContain('aria-label="Tandoor connection"');
  body = view('/settings/tandoor', true);
  expect(body).toContain('aria-label="Tandoor connection"');
  expect(body).not.toContain('Tandoor on private networks');
});
it('renders only the selected administrative view', () => {
  let body = view('/admin/ai', true);
  expect(body).toContain('aria-label="AI credentials"');
  expect(body).not.toContain('Check backup');
  body = view('/admin/restore', true);
  expect(body).toContain('Check backup');
  expect(body).toContain('Account to restore');
  expect(body).not.toContain('aria-label="AI credentials"');
});
it('allows the legacy own-account restore URL without administrative access', () => {
  const body = view('/settings/restore', false);
  expect(body).toContain('Restore JSON backup');
  expect(body).not.toContain('Administrator access is required.');
});
it('offers light/dark mode and colour scheme editing under Appearance', () => {
  const fetch = vi.fn();
  vi.stubGlobal('fetch', fetch);
  const body = view('/settings/appearance', false);
  expect(body).toContain('aria-label="Appearance"');
  expect(body).toContain('Light mode uses');
  expect(body).toContain('Dark mode uses');
  expect(body).toContain('Default light');
  expect(body).toContain('Default dark');
  expect(body).toContain('Duplicate');
  // The light/dark toggle lives in the Settings header.
  expect(body).toContain('theme-toggle');
  // Device-local: nothing is loaded from the server.
  expect(fetch).not.toHaveBeenCalled();
});

it('shows the server address for connecting the apps under App', () => {
  const body = view('/settings/app', false);
  expect(body).toContain('aria-label="App connection"');
  expect(body).toContain('https://tracker.test');
  // Browsers are not the app shell, so they cannot change its server.
  expect(body).not.toContain('Change server');
});

it('keeps personal import available without administrative UI', () => {
  const body = view('/settings/import', false);
  expect(body).toContain('Import MacroFactor history');
  expect(body).toContain('Import personal JSON data');
  expect(body).toContain('Restore JSON backup');
  expect(body).toContain('Personal JSON export');
  expect(body).not.toContain('Account to restore');
  expect(body).not.toContain('Personal export or JSON recovery backup');
  expect(body).not.toContain('Administrator access is required.');
  expect(body).not.toContain('aria-label="AI credentials"');
});
