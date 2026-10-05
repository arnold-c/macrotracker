import { expect, it } from 'vitest';
import source from './FoodSearch.svelte?raw';

it('shows macros by default for manual food searches and replacement searches', () => {
  expect(source).toContain('let showMacros = $state(true)');
  expect(source).toContain('if (showMacros && showResults && results)');
  expect(source).toContain('Show macros per 100 g');
});

it('hides suggestions in place and searches again only when restoring', () => {
  const updateHidden = source
    .split('async function updateHidden')[1]
    .split('function toggle(')[0];
  expect(updateHidden).toContain('if (!food && query.trim()) search();');
  expect(updateHidden).not.toContain('results = null');
  expect(updateHidden).not.toContain('onInput()');
  expect(source).toContain(
    'searchGroupFoods(results, group, enabled, used, favorites, recommendation, hidden)',
  );
});
