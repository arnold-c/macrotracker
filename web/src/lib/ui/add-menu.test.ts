import { expect, it } from 'vitest';
import source from './AddMenu.svelte?raw';
import diary from '../../routes/diary/+page.svelte?raw';
import nav from './NavMenu.svelte?raw';

it('uses the food-only menu in hour headers, leaving the main Add menu unrestricted', () => {
  expect(diary).toMatch(/<AddMenu[^>]*\bfoodOnly\b/);
  expect(nav).toContain('<AddMenu date={selectedDate} />');
  expect(source).toContain('foodOnly = false');
  const foodOnlySource = source.replace(
    /\{#if !foodOnly\}[\s\S]*?\{\/if\}/g,
    '',
  );
  expect(foodOnlySource).toContain("dated('/foods')");
  expect(foodOnlySource).toContain("dated('/scan')");
  expect(foodOnlySource).toContain("dated('/describe')");
  expect(foodOnlySource).not.toContain('href="/weight/new"');
  expect(foodOnlySource).not.toContain("dated('/custom-food')");
  expect(foodOnlySource).not.toContain('href="/recipe"');
});
