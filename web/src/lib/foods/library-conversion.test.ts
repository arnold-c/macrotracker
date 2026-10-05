import { describe, expect, it } from 'vitest';
import source from './LibrarySection.svelte?raw';
import editor from '../../routes/custom-food/+page.svelte?raw';
import { bulkActionConfirmation, libraryUsageLabel } from './library';

describe('library bulk actions', () => {
  it('offers selection in every category and keeps actions at the top while scrolling', () => {
    expect(source).toContain('bind:group={selected}');
    expect(source).toContain('aria-label={`Select ${food.name}`}');
    expect(source).not.toContain("source === 'custom' || source === 'recipe'");
    expect(source).toContain('{#if selected.length}');
    expect(source).toContain('role="toolbar"');
    expect(source).toContain('position: sticky;');
    expect(source).toContain('top: 0;');
    expect(source).toMatch(
      /\{#if source === 'import'\}[\s\S]*?applyBulkAction\('convert'\)/,
    );
    expect(source).toContain("applyBulkAction('delete')");
    expect(source).toContain("applyBulkAction('hide')");
    expect(source).toContain('<LibraryFoodView {food} />');
  });

  it('confirms a stable selection and clears it only on successful atomic changes', () => {
    const action = source
      .split('async function applyBulkAction')[1]
      .split('async function ignore')[0];
    expect(action).toContain('if (busy || !selected.length) return');
    expect(action).toContain('const ids = [...selected]');
    expect(action).toContain(
      'if (!confirm(bulkActionConfirmation(action, ids.length))) return',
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
  it('uses the food-search Circle X inside each item without needing selection', () => {
    expect(source).toContain("import { CircleX } from '@lucide/svelte'");
    const rows = source.split('{#each filteredFoods as food (food.id)}')[1];
    expect(rows).toContain('<CircleX size={22} aria-hidden="true" />');
    expect(rows).toContain(
      '<span class="icon-label" data-label="Ignore">Ignore</span>',
    );
    expect(rows).toMatch(
      /class="icon-action"[\s\S]*?onclick=\{\(\) => ignore\(food\)\}[\s\S]*?<CircleX[\s\S]*?data-label="Ignore"/,
    );
    expect(rows).toContain(
      'aria-label={`Ignore ${food.name} in future searches`}',
    );
    expect(rows).toContain('onclick={() => ignore(food)}');
    expect(rows).toContain('disabled={busy || food.hidden_from_search}');
    expect(rows).toContain('Already ignored in future searches');
  });

  it('ignores only the clicked food, retains selection, and reports success after saving', () => {
    const action = source
      .split('async function ignore')[1]
      .split('async function remove')[0];
    expect(action).toContain('if (busy || food.hidden_from_search) return');
    expect(action).toContain(
      '/foods/search/hidden/${encodeURIComponent(food.id)}',
    );
    expect(action).toContain("'PUT'");
    expect(action).toMatch(
      /if \([\s\S]*await change\([\s\S]*\)\s*actionNotice =/,
    );
    expect(action).not.toContain('selected');
    expect(action).not.toContain('confirm(');
    expect(action).toContain('Restore hidden suggestions');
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
    expect(source).toContain('{libraryUsageLabel(food)}');
    expect(source).toContain('food.hidden_from_search');
  });
});
