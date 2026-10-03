import { afterEach, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import MacroFactorImport from './MacroFactorImport.svelte';

afterEach(() => vi.unstubAllGlobals());
it('renders file review without eager AI metadata or importing on render', () => {
  const fetch = vi.fn();
  vi.stubGlobal('fetch', fetch);
  const { body } = render(MacroFactorImport);
  expect(body).toContain('Import MacroFactor history');
  expect(body).toContain('accept=".xlsx"');
  expect(body).toContain('accept=".csv"');
  expect(body).toContain('Preview import');
  expect(body).not.toContain('Confirm import');
  expect(fetch).not.toHaveBeenCalled();
});
