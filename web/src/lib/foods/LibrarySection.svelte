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
  import LibraryFoodView from '$lib/foods/LibraryFoodView.svelte';
  import MacroSummary from '$lib/progress/MacroSummary.svelte';
  import ShareItems from '$lib/foods/ShareItems.svelte';
  import { libraryShareItems } from '$lib/foods/sharing';
  import { api } from '$lib/api';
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
    libraryUsageLabel,
    type BulkAction,
    type StagedItem,
    type StagedRow,
  } from '$lib/foods/library';

  let { source }: { source: 'recipe' | 'custom' | 'import' } = $props();
  const category = $derived(categories.find((c) => c.source === source)!);
  type LibraryFood = Food & {
    usage_count: number;
    last_used_date: string | null;
    hidden_from_search: boolean;
    serving: {
      label: string;
      grams: number;
      nutrients: Record<string, number>;
    };
  };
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
      actionNotice = restoring
        ? `${food.name} restored to the main list and future searches.`
        : `${food.name} ignored in future searches. Use Undo Ignore in Ignored items to restore it.`;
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
      <li class="card">
        <div class="library-item-header">
          <div class="library-item-title">
            <label class="item-select"
              ><input
                type="checkbox"
                value={food.id}
                bind:group={selected}
                disabled={busy}
                aria-label={`Select ${food.name}`}
              /> Select</label
            >
            <div class="library-name-and-summary">
              <button
                type="button"
                class="library-view-toggle"
                aria-expanded={expandedIds.includes(food.id)}
                aria-controls={`library-view-${food.id}`}
                onclick={() =>
                  (expandedIds = toggleLibraryView(expandedIds, food.id))}
                >{food.name}</button
              >
              <div
                class="library-serving"
                aria-label={`${food.serving.label}, ${Number(food.serving.grams.toFixed(1))} g`}
              >
                <small
                  >{food.serving.label} · {Number(
                    food.serving.grams.toFixed(1),
                  )} g</small
                >
                <MacroSummary values={food.serving.nutrients} />
              </div>
            </div>
            {food.brand || ''}
            <small class="library-usage">{libraryUsageLabel(food)}</small>
            {#if food.hidden_from_search}<small class="library-usage"
                >Ignored in future searches</small
              >{/if}
          </div>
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
        </div>
        <div
          id={`library-view-${food.id}`}
          hidden={!expandedIds.includes(food.id)}
        >
          {#if expandedIds.includes(food.id)}<LibraryFoodView {food} />{/if}
        </div>
      </li>
    {/each}
  </ul>
{/snippet}

<svelte:head
  ><title>{category.label} · Library · Fitness Tracker</title></svelte:head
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
  <label class="library-search"
    >Search {category.label.toLowerCase()}
    <input
      type="search"
      bind:value={query}
      placeholder="Filter by name or brand…"
      aria-controls="library-foods ignored-foods"
    />
  </label>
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
    top: 0;
    z-index: 20;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
    margin: 1rem 0;
    padding: 0.75rem;
    background: var(--paper);
    border: 1px solid var(--ink);
    box-shadow: 0 4px 12px #0002;
  }
  .selection-actions button {
    margin: 0;
  }
  .library-usage {
    display: block;
    color: var(--ink-soft);
    margin-top: 0.25rem;
  }
  .item-select {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.75rem;
    margin-bottom: 0.5rem;
  }
  .library-search {
    display: block;
    margin: 1rem 0;
  }
  .library-search input {
    display: block;
    width: 100%;
    margin-top: 0.5rem;
  }
  .library-item-header {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 0.75rem;
  }
  .library-item-actions {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.25rem;
  }
  .library-item-title {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .library-name-and-summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1.25rem;
  }
  .library-serving {
    min-width: 0;
  }
  .library-serving small {
    display: block;
    color: var(--ink-soft);
    font-size: 0.75rem;
  }
  .library-view-toggle {
    padding: 0.25rem 0;
    margin: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    text-align: left;
    font: inherit;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .library-view-toggle:hover {
    text-decoration: underline;
    background: transparent;
  }
  .library-view-toggle:focus-visible {
    outline: 2px solid var(--ink);
    outline-offset: 3px;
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
    border: 1px solid var(--ink);
    border-radius: 0;
    font-size: 0.85rem;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .library-ai-import {
    background: var(--ink);
    color: var(--paper);
  }
  .library-ai-import:hover:not(:disabled),
  .library-ai-import:focus-visible {
    background: var(--ink-hover);
  }
  pre {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .attention,
  .ignored-items {
    border: 2px solid;
    padding: 1rem;
    margin-bottom: 1.5rem;
  }
  .attention {
    border-color: #d9730d;
    background: #fff1e0;
  }
  .ignored-items {
    border-color: #3976b8;
    background: #f0f6ff;
  }
  .attention summary,
  .ignored-items summary {
    font-weight: 600;
    cursor: pointer;
  }
  .attention summary {
    color: #8a3f00;
  }
  .ignored-items summary {
    color: #194c80;
  }
  .attention[open] summary,
  .ignored-items[open] summary {
    margin-bottom: 1rem;
  }
</style>
