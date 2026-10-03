import { afterEach, expect, it } from 'vitest';
import { render } from 'svelte/server';
import { authentication } from './auth';
import AdminAccounts from './AdminAccounts.svelte';
import SettingsTabs from '../ui/SettingsTabs.svelte';
import AdminTabs from './AdminTabs.svelte';

afterEach(() => authentication.set({ ready: false, account: null, error: '' }));
function account(is_admin: boolean) {
  authentication.set({
    ready: true,
    account: {
      user_id: 'legacy',
      username: 'user',
      is_admin,
      must_change_password: false,
    },
    error: '',
  });
}
it('shows administrator account management only to administrators, while personal import stays available', () => {
  account(false);
  let body = render(SettingsTabs, { props: { current: 'user' } }).body;
  expect(body).not.toContain('/settings/accounts');
  expect(body).not.toContain('/settings/ai');
  expect(body).not.toContain('/settings/restore');
  expect(body).toContain('/settings/import');
  account(true);
  body = render(SettingsTabs, { props: { current: 'accounts' } }).body;
  expect(body).toContain('/admin');
  expect(body).not.toContain('/settings/accounts');
  body = render(AdminTabs, { props: { current: 'accounts' } }).body;
  expect(body).toContain('/admin/accounts');
  expect(body).toContain('/admin/ai');
  expect(body).toContain('/admin/restore');
  account(false);
  expect(
    render(AdminTabs, { props: { current: 'accounts' } }).body,
  ).not.toContain('/admin/accounts');
});
it('makes reauthentication and non-destructive disable semantics explicit', () => {
  const { body } = render(AdminAccounts);
  expect(body).toContain('Your current administrator password');
  expect(body).toContain('Multiple users can be administrators');
  expect(body).toContain('last enabled administrator');
  expect(body).toContain('Disabling preserves records');
  expect(body.replace(/\s+/g, ' ')).toContain(
    'Delete access permanently removes credentials and sessions, not personal records',
  );
  expect(body).toContain('Create account');
  expect(body).toContain('autocomplete="new-password"');
});
