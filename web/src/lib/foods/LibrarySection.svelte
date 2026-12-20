<script lang="ts">
  import SearchVisibilityAction from './SearchVisibilityAction.svelte';
  import {
    writeRecipeDraft,
    writeDescribedIngredients,
  } from '../recipes/recipe-handoff';
  import { json } from '$lib/api';
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import LibraryFoodItem from '$lib/foods/LibraryFoodItem.svelte';
  import ShareItems from '$lib/foods/ShareItems.svelte';
  import TandoorChanges from '$lib/tandoor/TandoorChanges.svelte';
  import { libraryShareItems } from '$lib/foods/sharing';
  import { api } from '$lib/api';
  import SearchInput from '$lib/ui/SearchInput.svelte';
  import type { Food } from '$lib/foods/food-search';
  import {
    categories,
    attentionCount,
    editLink,
    filterLibraryFoods,
    partitionLibraryFoods,
    stagedRow,
    toggleLibraryView,
    bulkActionConfirmation,
    searchVisibilityNotice,
    type BulkAction,
    type LibraryFood,
    type StagedItem,
    type StagedRow,
  } from '$lib/foods/library';

  let { source }: { source: 'recipe' | 'custom' | 'import' } = $props();
  const category = $derived(categories.find((c) => c.source === source)!);
  let foods = $state<LibraryFood[]>([]);
  let staging = $state<StagedItem[]>([]);
  let rows = $state<Record<string, StagedRow>>({});
  let error = $state('');
  let actionNotice = $state('');
  let converted = $state(false);
  let loaded = $state(false);
  let busy = $state(false);
  let query = $state('');
  let expandedIds = $state<string[]>([]);
  let selected = $state<string[]>([]);
  const shareItems = $derived(libraryShareItems(foods, selected));
  const selectedIgnoredIds = $derived(
    foods
      .filter((food) => food.hidden_from_search && selected.includes(food.id))
      .map((food) => food.id),
  );
  const groups = $derived(partitionLibraryFoods(foods));
  const filteredFoods = $derived(filterLibraryFoods(groups.active, query));
  const filteredIgnoredFoods = $derived(filterLibraryFoods(groups.ignored, query));
  const mine = $derived(staging.filter((item) => item.category === source));
  const attention = $derived(attentionCount(staging, source));

  async function load() {
    try {
      const result = await api<{ foods: LibraryFood[]; staging: StagedItem[] }>(
        '/library',
      );
      foods = result.foods.filter((food) => food.source === source);
      selected = selected.filter((id) => foods.some((food) => food.id === id));
      staging = result.staging;
      loaded = true;
      for (const item of staging) {
        if (!rows[item.id]) rows[item.id] = stagedRow(item);
      }
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not load library';
    }
  }
  onMount(() => {
    void load();
    const timer = setInterval(() => {
      if (!busy) void load();
    }, 5000);
    return () => clearInterval(timer);
  });
  async function change(path: string, method: string, body?: unknown) {
    busy = true;
    error = '';
    try {
      await api<void>(path, {
        method,
        ...(body
          ? {
              ...json(body),
            }
          : {}),
      });
      await load();
      return true;
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not update library';
      return false;
    } finally {
      busy = false;
    }
  }
  async function buildManually(item: StagedItem, useAi = false) {
    const row = rows[item.id];
    writeRecipeDraft({
      name: row.name,
      servings: row.servings,
      cookedGrams: row.grams ?? 0,
      yieldEdited: !!row.grams,
      ingredients: [],
      notice: `Exported ingredients to add (nutrition is not carried over):\n${row.ingredients}`,
      stagingId: item.id,
      original: {
        ingredients: row.ingredients,
        grams: row.grams,
        servings: row.servings,
        nutrients: row.nutrients,
      },
    });
    writeDescribedIngredients([]);
    await goto(useAi ? '/describe?recipe=1&auto=1' : '/recipe');
  }
  async function applyBulkAction(action: BulkAction) {
    if (busy || !selected.length) return;
    const ids =
      action === 'restore' ? [...selectedIgnoredIds] : [...selected];
    if (!ids.length || !confirm(bulkActionConfirmation(action, ids.length))) return;
    actionNotice = '';
    converted = false;
    if (await change('/library/foods/bulk', 'POST', { ids, action })) {
      selected = [];
      converted = action === 'convert';
      const result =
        action === 'convert'
          ? 'converted to custom foods'
          : action === 'delete'
            ? 'deleted from the library'
            : action === 'restore'
              ? 'restored to the main list and future searches'
              : 'ignored in future searches';
      actionNotice = `${ids.length} ${ids.length === 1 ? 'item' : 'items'} ${result}.`;
    }
  }
  async function toggleIgnore(food: LibraryFood) {
    if (busy) return;
    const restoring = food.hidden_from_search;
    actionNotice = '';
    converted = false;
    if (
      await change(
        `/foods/search/hidden/${encodeURIComponent(food.id)}`,
        restoring ? 'DELETE' : 'PUT',
      )
    )
      actionNotice = searchVisibilityNotice(food.name, restoring);
  }
  async function remove(food: Food) {
    if (
      !confirm(
        `Delete ${food.name} from your library and future searches? Existing diary entries and nutrition snapshots will be preserved.`,
      )
    )
      return;
    await change(`/library/foods/${encodeURIComponent(food.id)}`, 'DELETE');
  }
</script>

{#snippet foodList(items: LibraryFood[], listId: string)}
  <ul id={listId}>
    {#each items as food (food.id)}
      <LibraryFoodItem
        {food}
        expanded={expandedIds.includes(food.id)}
        ontoggle={() => (expandedIds = toggleLibraryView(expandedIds, food.id))}
      >
        {#snippet leading()}
          <label class="item-select"
            ><input
              type="checkbox"
              value={food.id}
              bind:group={selected}
              disabled={busy}
              aria-label={`Select ${food.name}`}
            /> Select</label
          >
        {/snippet}
        {#snippet actions()}
          <div class="library-item-actions">
            <EditDeleteAction
              kind="edit"
              ariaLabel={`Edit ${food.name}`}
              href={editLink(food)}
            />
            <SearchVisibilityAction
              foodName={food.name}
              ignored={food.hidden_from_search}
              disabled={busy}
              onclick={() => toggleIgnore(food)}
            />
          </div>
          <EditDeleteAction
            kind="delete"
            label="Delete"
            ariaLabel={`Delete ${food.name}`}
            danger
            disabled={busy}
            onclick={() => remove(food)}
          />
        {/snippet}
      </LibraryFoodItem>
    {/each}
  </ul>
{/snippet}

<svelte:head
  ><title>{category.label} · Library · Macro Tracker</title></svelte:head
>
<main>
  <AppHeader title={category.label} />
  {#if selected.length}
    <div
      class="selection-actions"
      role="toolbar"
      aria-label="Selected library items"
    >
      <strong role="status">{selected.length} selected</strong>
      {#if source === 'import'}
        <button
          type="button"
          disabled={busy}
          onclick={() => applyBulkAction('convert')}
          >Convert to custom foods</button
        >
      {/if}
      <EditDeleteAction
        kind="delete"
        label="Delete selected"
        ariaLabel="Delete selected library items"
        danger
        disabled={busy}
        onclick={() => applyBulkAction('delete')}
      />
      <button
        type="button"
        class="quiet"
        disabled={busy}
        onclick={() => applyBulkAction('hide')}
        >Ignore in future searches</button
      >
      {#if selectedIgnoredIds.length}
        <SearchVisibilityAction
          foodName="selected ignored items"
          ignored
          disabled={busy}
          onclick={() => applyBulkAction('restore')}
        />
      {/if}
      {#if shareItems.length}<ShareItems items={shareItems} disabled={busy} />{/if}
      <button
        type="button"
        class="quiet"
        disabled={busy}
        onclick={() => (selected = [])}
        >Unselect all</button
      >
    </div>
  {/if}
  <div class="library-search">
    <SearchInput
      label={`Search ${category.label.toLowerCase()}`}
      bind:value={query}
      placeholder="Filter by name or brand…"
      aria-controls="library-foods ignored-foods"
    />
  </div>
  <p><a href="/library">Back to library</a></p>
  {#if source === 'import'}
    <p>
      Tap a food's name to view its nutrition and servings. Select items with
      their checkboxes, then use the floating actions to convert them to custom
      foods, delete them, or ignore them in future searches.
    </p>
  {/if}
  {#if actionNotice}
    <p role="status">
      {actionNotice}
      {#if converted}<a href="/library/custom">View Custom foods</a>{/if}
    </p>
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if source === 'recipe'}<TandoorChanges />{/if}
  {#if groups.ignored.length}
    <details class="ignored-items">
      <summary>
        Ignored items ({groups.ignored.length})
        {#if query.trim()} · {filteredIgnoredFoods.length} matching{/if}
      </summary>
      {#if !filteredIgnoredFoods.length}
        <p>No ignored items match “{query.trim()}”.</p>
      {/if}
      {@render foodList(filteredIgnoredFoods, 'ignored-foods')}
    </details>
  {/if}
  {#if attention > 0 || mine.length}
    <details class="attention">
      <summary>
        {attention} need{attention === 1 ? 's' : ''} attention
        {#if mine.length > attention}
          · {mine.length - attention} queued or processing{/if}
      </summary>
      {#each mine as item (item.id)}
        <div class="card">
          <strong>{item.name}</strong>
          <p>
            {item.state === 'running'
              ? 'Reconstructing ingredients…'
              : item.state === 'pending'
                ? 'Queued for ingredient reconstruction'
                : item.error}
          </p>
          {#if item.food_id}
            <EditDeleteAction
              kind="edit"
              label="Review / edit"
              ariaLabel={`Review / edit ${item.name}`}
              href={editLink({ id: item.food_id, source: item.category })}
            />
          {:else if item.category === 'custom'}
            <EditDeleteAction
              kind="edit"
              ariaLabel={`Edit ${item.name}`}
              href={`/custom-food?staging=${encodeURIComponent(item.id)}`}
            />
          {:else}
            <p>
              Import with AI uses the listed ingredients as-is. Recipe weight is
              calculated from their total mass.
            </p>
            {#if rows[item.id].ingredients}<details open>
                <summary>Exported ingredients</summary>
                <pre>{rows[item.id].ingredients}</pre>
              </details>{/if}
          {/if}
          {#if item.state === 'needs_review'}
            <div class="staging-actions">
              {#if item.category !== 'custom'}<button
                  class="library-ai-import"
                  disabled={busy}
                  onclick={() =>
                    item.food_id
                      ? change(
                          `/library/staging/${encodeURIComponent(item.id)}/retry`,
                          'POST',
                          {},
                        )
                      : buildManually(item, true)}
                  >{item.food_id
                    ? 'Retry AI reconstruction'
                    : 'Import with AI'}</button
                >{/if}
              {#if !item.food_id && item.category === 'recipe'}<button
                  disabled={busy}
                  onclick={() => buildManually(item)}
                  >Build recipe manually</button
                >{/if}
              {#if !item.food_id}<EditDeleteAction
                  kind="delete"
                  label="Discard"
                  ariaLabel={`Discard staged import ${item.name}`}
                  disabled={busy}
                  onclick={() => {
                    if (confirm(`Discard staged import ${item.name}?`))
                      void change(
                        `/library/staging/${encodeURIComponent(item.id)}`,
                        'DELETE',
                      );
                  }}
                />{/if}
            </div>
          {/if}
        </div>
      {/each}
    </details>
  {/if}
  {#if !loaded}<p>Loading…</p>{/if}
  <section>
    <h2>{category.label} ({groups.active.length})</h2>
    {#if category.create}<p>
        <a href={category.create}
          >Create {source === 'recipe' ? 'recipe' : 'custom food'}</a
        >
      </p>{/if}
    {#if loaded}
      <p role="status">
        {#if !foods.length}No {category.label.toLowerCase()} yet.
        {:else if !groups.active.length}All {category.label.toLowerCase()} are in Ignored items above.
        {:else if !filteredFoods.length}No {category.label.toLowerCase()} match “{query.trim()}”.
        {:else if query.trim()}Showing {filteredFoods.length} of {groups.active.length}
          {category.label.toLowerCase()}.
        {/if}
      </p>
    {/if}
    {@render foodList(filteredFoods, 'library-foods')}
  </section>
</main>

<style>
  .selection-actions {
    position: sticky;
    top: var(--safe-top);
    z-index: 20;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
    margin: 1rem 0;
    padding: 0.75rem 1rem;
    background: var(--raised);
    border: 1px solid var(--hairline);
    border-radius: var(--radius);
    box-shadow: var(--shadow-md);
  }
  .selection-actions button {
    margin: 0;
  }
  .item-select {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.75rem;
    margin-bottom: 0.5rem;
  }
  .library-search {
    margin: 1rem 0;
  }
  .library-search :global(.search-input) {
    margin-top: 0.5rem;
  }
  .library-item-actions {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.25rem;
  }
  .staging-actions {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
    gap: 0.75rem;
    margin-top: 0.75rem;
  }
  .staging-actions button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 3rem;
    margin: 0;
    padding: 0.75rem 1.5rem;
    border-radius: var(--radius-sm);
    font-size: 0.95rem;
    font-weight: 600;
  }
  .library-ai-import {
    border-color: transparent;
    background: var(--accent);
    color: var(--on-accent);
  }
  .library-ai-import:hover:not(:disabled),
  .library-ai-import:focus-visible {
    background: var(--accent-hover);
  }
  pre {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .attention,
  .ignored-items {
    border: 1px solid;
    border-radius: var(--radius);
    padding: 1rem 1.25rem;
    margin-bottom: 1.5rem;
  }
  .attention {
    border-color: var(--warning);
    background: var(--warning-soft);
  }
  .ignored-items {
    border-color: var(--info);
    background: var(--info-soft);
  }
  .attention summary,
  .ignored-items summary {
    font-weight: 600;
    cursor: pointer;
  }
  .attention summary {
    color: var(--warning-ink);
  }
  .ignored-items summary {
    color: var(--info-ink);
  }
  .attention[open] summary,
  .ignored-items[open] summary {
    margin-bottom: 1rem;
  }
</style>
