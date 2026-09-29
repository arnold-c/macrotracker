import { afterEach, expect, it, vi } from 'vitest';
import { readSources, sources } from './source-preferences';

afterEach(() => vi.unstubAllGlobals());

it('filters invalid saved sources and restores missing sources in order', () => {
  vi.stubGlobal('localStorage', {
    getItem: () => JSON.stringify({ order: ['custom', 'bogus', 'custom', 'off'], enabled: ['custom', 'bogus'] })
  });
  expect(readSources()).toEqual({
    order: ['custom', 'off', ...sources.filter((source) => source !== 'custom' && source !== 'off')],
    enabled: ['custom']
  });
});

it('uses defaults when saved preferences are malformed', () => {
  vi.stubGlobal('localStorage', { getItem: () => JSON.stringify({ order: 'custom', enabled: null }) });
  expect(readSources()).toEqual({ order: [...sources], enabled: [...sources] });
});
