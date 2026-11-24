import { expect, it } from 'vitest';
import source from './FoodSearch.svelte?raw';

it('shows macros by default for manual food searches and replacement searches', () => {
  expect(source).toContain('let showMacros = $state(true)');
  expect(source).toContain(
    'if (showMacros && showResults && results && !results.macros)',
  );
  expect(source).toContain('Show macros per 100 g');
});

it('shows macros from search responses without a request per result', () => {
  expect(source).toContain('? (results.macros[food.id] ?? [])');
  expect(source).toContain('{@const macros = macrosOf(food)}');
});

it('places the cursor in the food search and AI describe boxes on arrival', async () => {
  const foods = (await import('../../routes/foods/+page.svelte?raw')).default;
  const describe = (await import('../../routes/describe/+page.svelte?raw'))
    .default;
  expect(source).toContain('<SearchInput\n    {autofocus}');
  expect(source).toContain('autofocus = false,');
  expect(foods).toMatch(/<FoodSearch[^>]*\n\s*autofocus\n/);
  expect(describe).toContain('<textarea\n        autofocus');
});

it('folds each result section with a remembered disclosure toggle', () => {
  expect(source).toContain('<details\n        class="search-group"');
  expect(source).toContain('open={!folded.includes(group)}');
  expect(source).toContain(
    'ontoggle={(event) => fold(group, !event.currentTarget.open)}',
  );
  expect(source).toContain('<small>({foods.length})</small>');
  expect(source).toContain('folded = readFolded();');
});

it('searches personal foods and the catalogue on every keystroke', () => {
  const search = source
    .split('function search()')[1]
    .split('async function load')[0];
  expect(search).toContain('pending?.abort()');
  expect(search).toContain('results = liveResults(text, personal, catalogue)');
  expect(search).toContain("void load('personal', text, signal)");
  expect(search).toContain("void load('catalogue', text, signal)");
  expect(search).not.toContain('setTimeout');
  expect(source).toContain('`/foods/search/${scope}?complete_macros=true');
  expect(source).toContain('{#if !searching && ![...results.custom');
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
