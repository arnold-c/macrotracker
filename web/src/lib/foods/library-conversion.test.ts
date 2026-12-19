import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import SearchVisibilityAction from './SearchVisibilityAction.svelte';
import source from './LibrarySection.svelte?raw';
import item from './LibraryFoodItem.svelte?raw';
import databasePage from '../../routes/library/database/+page.svelte?raw';
import libraryIndex from '../../routes/library/+page.svelte?raw';
import editor from '../../routes/custom-food/+page.svelte?raw';
import {
  bulkActionConfirmation,
  databaseSourceLabel,
  libraryUsageLabel,
  searchVisibilityNotice,
} from './library';

describe('library bulk actions', () => {
  it('offers selection in every category and keeps actions at the top while scrolling', () => {
    expect(source).toContain('bind:group={selected}');
    expect(source).toContain('aria-label={`Select ${food.name}`}');
    expect(source).not.toContain("source === 'custom' || source === 'recipe'");
    expect(source).toContain('{#if selected.length}');
    expect(source).toContain('role="toolbar"');
    expect(source).toContain('position: sticky;');
    // Below the status bar in the Android app, at the very top elsewhere.
    expect(source).toContain('top: var(--safe-top);');
    expect(source).toMatch(
      /\{#if source === 'import'\}[\s\S]*?applyBulkAction\('convert'\)/,
    );
    expect(source).toContain("applyBulkAction('delete')");
    expect(source).toContain("applyBulkAction('hide')");
    expect(source).toContain('<LibraryFoodItem');
    expect(item).toContain('<LibraryFoodView {food} />');
  });

  it('confirms a stable selection and clears it only on successful atomic changes', () => {
    const action = source
      .split('async function applyBulkAction')[1]
      .split('async function toggleIgnore')[0];
    expect(action).toContain('if (busy || !selected.length) return');
    expect(action).toMatch(
      /const ids =\s*action === 'restore' \? \[\.\.\.selectedIgnoredIds\] : \[\.\.\.selected\]/,
    );
    expect(action).toContain(
      'if (!ids.length || !confirm(bulkActionConfirmation(action, ids.length))) return',
    );
    expect(action).toContain(
      "if (await change('/library/foods/bulk', 'POST', { ids, action })) {",
    );
    expect(action).toContain('selected = []');
    expect(source).toContain('await load();');
  });

  it('explains conversion, deletion and reversible search exclusions', () => {
    expect(bulkActionConfirmation('convert', 2)).toContain('2 selected items');
    expect(bulkActionConfirmation('convert', 2)).toContain(
      'diary history will be preserved',
    );
    expect(bulkActionConfirmation('delete', 1)).toContain('1 selected item');
    expect(bulkActionConfirmation('delete', 1)).toContain(
      'nutrition snapshots will be preserved',
    );
    expect(bulkActionConfirmation('hide', 3)).toContain('stay in your library');
    expect(bulkActionConfirmation('hide', 3)).toContain('Restore hidden suggestions');
  });
});

describe('per-item search exclusion', () => {
  const props = { foodName: 'Bread', onclick: () => {} };
  it('shows Ignore under a Circle X for active foods', () => {
    const { body } = render(SearchVisibilityAction, {
      props: { ...props, ignored: false },
    });
    expect(body).toContain('aria-label="Ignore Bread in future searches"');
    expect(body).toContain('data-label="Ignore"');
    expect(body).toContain('lucide-circle-x');
    expect(body).not.toContain('Undo Ignore');
    expect(body).not.toContain('disabled');
  });

  it('shows an undo arrow inside a circle and Undo Ignore for ignored foods', () => {
    const { body } = render(SearchVisibilityAction, {
      props: { ...props, ignored: true },
    });
    expect(body).toContain('aria-label="Undo Ignore Bread"');
    expect(body).toContain('data-label="Undo Ignore"');
    expect(body).toContain('undo-ignore-icon');
    expect(body).toContain('<circle');
    expect(body).toContain('undo-arrow');
    expect(body).toContain('width="14"');
    expect(body).not.toContain('lucide-circle-x');
    expect(body).not.toContain('disabled');
  });

  it('disables both actions only while a change is in flight', () => {
    for (const ignored of [true, false])
      expect(
        render(SearchVisibilityAction, {
          props: { ...props, ignored, disabled: true },
        }).body,
      ).toContain('disabled');
    expect(source).toContain('ignored={food.hidden_from_search}');
    expect(source).toContain('onclick={() => toggleIgnore(food)}');
  });

  it('uses a food-scoped delete to undo ignoring without clearing selection or other exclusions', () => {
    const action = source
      .split('async function toggleIgnore')[1]
      .split('async function remove')[0];
    expect(action).toContain('if (busy) return');
    expect(action).toContain('const restoring = food.hidden_from_search');
    expect(action).toContain(
      '/foods/search/hidden/${encodeURIComponent(food.id)}',
    );
    expect(action).toContain("restoring ? 'DELETE' : 'PUT'");
    expect(action).not.toContain('selected');
    expect(action).not.toContain('confirm(');
    expect(action).toContain('searchVisibilityNotice(food.name, restoring)');
    expect(searchVisibilityNotice('Bread', true)).toBe(
      'Bread restored to the main list and future searches.',
    );
    expect(searchVisibilityNotice('Bread', false)).toContain(
      'Use Undo Ignore in Ignored items',
    );
  });

  it('offers bulk undo only for selected ignored items', () => {
    expect(source).toContain('{#if selectedIgnoredIds.length}');
    expect(source).toContain(
      'food.hidden_from_search && selected.includes(food.id)',
    );
    expect(source).toContain("applyBulkAction('restore')");
    expect(bulkActionConfirmation('restore', 2)).toContain('2 selected items');
    expect(bulkActionConfirmation('restore', 2)).toContain(
      'Other ignored foods will remain ignored',
    );
  });
});

describe('folded ignored section', () => {
  it('starts folded at the top, displays counts, and renders the same item controls', () => {
    expect(source).toContain('<details class="ignored-items">');
    expect(source).not.toContain('<details class="ignored-items" open');
    const section = source
      .split('<details class="ignored-items">')[1]
      .split('</details>')[0];
    expect(section).toContain('Ignored items ({groups.ignored.length})');
    expect(section).toContain('{filteredIgnoredFoods.length} matching');
    expect(section).toContain("foodList(filteredIgnoredFoods, 'ignored-foods')");
    expect(source).toContain("foodList(filteredFoods, 'library-foods')");
    expect(source.indexOf('<details class="ignored-items">')).toBeLessThan(
      source.indexOf('<details class="attention">'),
    );
  });

  it('styles only the folded box blue and keeps ignored foods out of main-list counts and search results', () => {
    expect(source).toContain('partitionLibraryFoods(foods)');
    expect(source).toContain('filterLibraryFoods(groups.active, query)');
    expect(source).toContain('filterLibraryFoods(groups.ignored, query)');
    expect(item).toContain('<li class="card">');
    expect(source).not.toContain('class:ignored-food');
    expect(source).not.toContain('.ignored-food {');
    expect(source).toContain('border-color: var(--info);');
    expect(source).toContain('background: var(--info-soft);');
    expect(source).toContain('{category.label} ({groups.active.length})');
    expect(source).toContain('are in Ignored items above');
  });
});

describe('saving imported food edits', () => {
  it('explains promotion on save and navigates to custom foods only after the update succeeds', () => {
    expect(editor).toContain('Saving an imported food moves it to Custom foods');
    expect(editor).toContain(
      'Opening this editor without saving leaves it imported.',
    );
    const save = editor.split('async function save')[1];
    expect(save).toMatch(
      /if \(editId\) \{\s*await api<void>\([\s\S]*?method: 'PUT'[\s\S]*?revise_history: reviseHistory[\s\S]*?await goto\('\/library\/custom'\)/,
    );
  });
});

describe('library usage', () => {
  it('shows usage for every food including never-used items', () => {
    expect(libraryUsageLabel({ usage_count: 0, last_used_date: null })).toBe(
      'Used 0 times · Never logged',
    );
    expect(
      libraryUsageLabel({ usage_count: 1, last_used_date: '2026-01-03' }),
    ).toBe('Used 1 time · Last used: 2026-01-03');
    expect(
      libraryUsageLabel({ usage_count: 42, last_used_date: '2026-02-04' }),
    ).toBe('Used 42 times · Last used: 2026-02-04');
    expect(item).toContain('{libraryUsageLabel(food)}');
    expect(item).toContain('food.hidden_from_search');
  });
});

describe('database foods', () => {
  it('names reference catalogues and falls back to the raw source', () => {
    expect(databaseSourceLabel('cnf')).toBe('Canadian Nutrient File');
    expect(databaseSourceLabel('usda')).toBe('USDA FoodData Central');
    expect(databaseSourceLabel('off')).toBe('Open Food Facts');
    expect(databaseSourceLabel('other')).toBe('OTHER');
  });

  it('lists logged catalogue foods read-only apart from search exclusion', () => {
    expect(libraryIndex).toContain('href="/library/database"');
    expect(databasePage).toContain("api<{ foods: LibraryFood[] }>('/library/database')");
    expect(databasePage).toContain('<LibraryFoodItem');
    expect(databasePage).toContain('{databaseSourceLabel(food.source)}');
    expect(databasePage).toContain('onclick={() => toggleIgnore(food)}');
    expect(databasePage).toContain('searchVisibilityNotice(food.name, restoring)');
    expect(databasePage).toContain('partitionLibraryFoods(foods)');
    expect(databasePage).not.toContain('bind:group={selected}');
    expect(databasePage).not.toContain('/library/foods/');
  });
});
