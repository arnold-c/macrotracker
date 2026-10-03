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
