<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import LibraryFoodItem from '$lib/foods/LibraryFoodItem.svelte';
  import SearchVisibilityAction from '$lib/foods/SearchVisibilityAction.svelte';
  import { api } from '$lib/api';
  import SearchInput from '$lib/ui/SearchInput.svelte';
  import {
    databaseSourceLabel,
    filterLibraryFoods,
    partitionLibraryFoods,
    searchVisibilityNotice,
    toggleLibraryView,
    type LibraryFood,
  } from '$lib/foods/library';

  let foods = $state<LibraryFood[]>([]);
  let error = $state('');
  let notice = $state('');
  let loaded = $state(false);
  let busy = $state(false);
  let query = $state('');
  let expandedIds = $state<string[]>([]);
  const groups = $derived(partitionLibraryFoods(foods));
  const filteredFoods = $derived(filterLibraryFoods(groups.active, query));
  const filteredIgnoredFoods = $derived(
    filterLibraryFoods(groups.ignored, query),
  );

  async function load() {
    try {
      foods = (await api<{ foods: LibraryFood[] }>('/library/database')).foods;
      loaded = true;
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not load database foods';
    }
  }
  onMount(() => {
    void load();
  });
  async function toggleIgnore(food: LibraryFood) {
    if (busy) return;
    const restoring = food.hidden_from_search;
    busy = true;
    error = '';
    notice = '';
    try {
      await api<void>(`/foods/search/hidden/${encodeURIComponent(food.id)}`, {
        method: restoring ? 'DELETE' : 'PUT',
      });
      await load();
      notice = searchVisibilityNotice(food.name, restoring);
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not update search';
    } finally {
      busy = false;
    }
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
        {#snippet details()}
          <small class="database-source">{databaseSourceLabel(food.source)}</small>
        {/snippet}
        {#snippet actions()}
          <SearchVisibilityAction
            foodName={food.name}
            ignored={food.hidden_from_search}
            disabled={busy}
            onclick={() => toggleIgnore(food)}
          />
        {/snippet}
      </LibraryFoodItem>
    {/each}
  </ul>
{/snippet}

<svelte:head><title>Database foods · Library · Macro Tracker</title></svelte:head>
<main>
  <AppHeader title="Database foods" />
  <div class="library-search">
    <SearchInput
      label="Search database foods"
      bind:value={query}
      placeholder="Filter by name or brand…"
      aria-controls="library-foods ignored-foods"
    />
  </div>
  <p><a href="/library">Back to library</a></p>
  <p>
    Foods from the Canadian Nutrient File, USDA FoodData Central and Open Food
    Facts that you have logged. Recipes, custom foods and imported foods have
    their own Library sections. Tap a food's name to view its nutrition and
    servings.
  </p>
  {#if notice}<p role="status">{notice}</p>{/if}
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
  {#if !loaded && !error}<p>Loading…</p>{/if}
  <section>
    <h2>Database foods ({groups.active.length})</h2>
    {#if loaded}
      <p role="status">
        {#if !foods.length}No database foods logged yet.
        {:else if !groups.active.length}All database foods are in Ignored items above.
        {:else if !filteredFoods.length}No database foods match “{query.trim()}”.
        {:else if query.trim()}Showing {filteredFoods.length} of {groups.active.length}
          database foods.
        {/if}
      </p>
    {/if}
    {@render foodList(filteredFoods, 'library-foods')}
  </section>
</main>

<style>
  .database-source {
    display: block;
    color: var(--ink-soft);
    margin-top: 0.25rem;
  }
  .library-search {
    margin: 1rem 0;
  }
  .library-search :global(.search-input) {
    margin-top: 0.5rem;
  }
  .ignored-items {
    border: 1px solid var(--info);
    border-radius: var(--radius);
    background: var(--info-soft);
    padding: 1rem 1.25rem;
    margin-bottom: 1.5rem;
  }
  .ignored-items summary {
    font-weight: 600;
    cursor: pointer;
    color: var(--info-ink);
  }
  .ignored-items[open] summary {
    margin-bottom: 1rem;
  }
</style>
