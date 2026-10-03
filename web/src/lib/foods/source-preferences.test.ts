import { afterEach, expect, it, vi } from 'vitest';
import {
  moveSource,
  readSources,
  saveSources,
  sources,
} from './source-preferences';

afterEach(() => vi.unstubAllGlobals());

it('defaults to custom, recipes, imported, USDA, CNF and OFF', () => {
  expect(readSources().order).toEqual([
    'custom',
    'recipe',
    'import',
    'usda',
    'cnf',
    'off',
  ]);
});

it('moves sources one place in either direction without changing the original order', () => {
  const order = [...sources];
  expect(moveSource(order, 'usda', -1)).toEqual([
    'custom',
    'recipe',
    'usda',
    'import',
    'cnf',
    'off',
  ]);
  expect(moveSource(order, 'recipe', 1)).toEqual([
    'custom',
    'import',
    'recipe',
    'usda',
    'cnf',
    'off',
  ]);
  expect(order).toEqual(sources);
});

it('does not move past either end or insert missing sources', () => {
  expect(moveSource([...sources], 'custom', -1)).toEqual(sources);
  expect(moveSource([...sources], 'off', 1)).toEqual(sources);
  expect(moveSource(['custom'], 'usda', 1)).toEqual(['custom']);
});

it('preserves saved priority and disabled sources after reordering', () => {
  let stored = JSON.stringify({
    order: [...sources].reverse(),
    enabled: ['custom', 'usda'],
  });
  vi.stubGlobal('localStorage', {
    getItem: () => stored,
    setItem: (_key: string, value: string) => {
      stored = value;
    },
  });
  const preference = readSources();
  expect(preference.order).toEqual([...sources].reverse());
  const order = moveSource(preference.order, 'custom', -1);
  saveSources(order, preference.enabled);
  expect(readSources()).toEqual({ order, enabled: ['custom', 'usda'] });
});

it('filters invalid saved sources and restores missing sources in order', () => {
  vi.stubGlobal('localStorage', {
    getItem: () =>
      JSON.stringify({
        order: ['custom', 'bogus', 'custom', 'off'],
        enabled: ['custom', 'bogus'],
      }),
  });
  expect(readSources()).toEqual({
    order: [
      'custom',
      'off',
      ...sources.filter((source) => source !== 'custom' && source !== 'off'),
    ],
    enabled: ['custom'],
  });
});

it('uses defaults when saved preferences are malformed', () => {
  vi.stubGlobal('localStorage', {
    getItem: () => JSON.stringify({ order: 'custom', enabled: null }),
  });
  expect(readSources()).toEqual({ order: [...sources], enabled: [...sources] });
});
