import { afterEach, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import RecoveryImport from './RecoveryImport.svelte';
import ExportData from './ExportData.svelte';
import ResetData from './ResetData.svelte';

afterEach(() => vi.unstubAllGlobals());
it('keeps recovery distinct from portable import and requires a file before checking', () => {
  const fetch = vi.fn();
  vi.stubGlobal('fetch', fetch);
  const { body } = render(RecoveryImport);
  expect(body.replace(/\s+/g, ' ')).toContain('requires the original owner ID');
  expect(body).toContain('Check backup');
  expect(body).toContain('aria-label="JSON backup recovery"');
  expect(body).toContain('disabled');
  expect(body).not.toContain('Confirm restore');
  expect(fetch).not.toHaveBeenCalled();
  expect(body).not.toContain('Your current administrator password');
  expect(body).not.toContain('Account to restore');
});
it('makes administrator recovery target and reauthentication explicit without fetching on render', () => {
  const fetch = vi.fn();
  vi.stubGlobal('fetch', fetch);
  const { body } = render(RecoveryImport, { props: { administrative: true } });
  expect(body).toContain('Account to restore');
  expect(body).toContain('Your current administrator password');
  expect(body).toContain('autocomplete="current-password"');
  expect(body.replace(/\s+/g, ' ')).toContain('match the selected account');
  expect(body).toContain('disabled');
  expect(fetch).not.toHaveBeenCalled();
});
it('keeps separate portable, recovery and CSV export formats', () => {
  const { body } = render(ExportData);
  expect(body).toContain('/api/v1/data/personal/export');
  expect(body).toContain('/api/v1/data/export');
  expect(body).toContain('/api/v1/data/export/csv');
  expect(body).toContain('fitness-tracker-personal-data.json');
  expect(body).toContain('fitness-tracker-backup.json');
  expect(body).toContain('fitness-tracker-csv-backup.zip');
});
it('never performs destructive reset on render', () => {
  const fetch = vi.fn();
  vi.stubGlobal('fetch', fetch);
  const { body } = render(ResetData);
  expect(body).toContain('Reset my data');
  expect(body.replace(/\s+/g, ' ')).toContain('reference foods remain');
  expect(fetch).not.toHaveBeenCalled();
});
