import { expect, it } from 'vitest';
import source from './FoodSearch.svelte?raw';

it('shows macros by default for manual food searches and replacement searches', () => {
  expect(source).toContain('let showMacros = $state(true)');
  expect(source).toContain('if (showMacros && showResults && results)');
  expect(source).toContain('Show macros per 100 g');
});
