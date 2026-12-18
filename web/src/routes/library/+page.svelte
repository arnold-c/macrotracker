<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import { api } from '$lib/api';
  import type { Food } from '$lib/foods/food-search';
  import { categories, attentionCount, type StagedItem } from '$lib/foods/library';

  const paths = {
    recipe: '/library/recipes',
    custom: '/library/custom',
    import: '/library/imported',
  };
  let foods = $state<Food[]>([]);
  let databaseCount = $state<number | null>(null);
  let staging = $state<StagedItem[]>([]);
  let error = $state('');
  let loaded = $state(false);
  const total = $derived(
    categories.reduce((sum, c) => sum + attentionCount(staging, c.source), 0),
  );
  const queued = $derived(
    staging.filter(
      (item) => item.state === 'pending' || item.state === 'running',
    ).length,
  );
  async function load() {
    try {
      const result = await api<{ foods: Food[]; staging: StagedItem[] }>(
        '/library',
      );
      foods = result.foods;
      staging = result.staging;
      loaded = true;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not load library';
    }
  }
  async function loadDatabaseCount() {
    try {
      databaseCount = (await api<{ foods: Food[] }>('/library/database')).foods
        .length;
    } catch {
      // The card still links to the page, which reports its own errors.
    }
  }
  onMount(() => {
    void load();
    void loadDatabaseCount();
    const timer = setInterval(() => void load(), 5000);
    return () => clearInterval(timer);
  });
</script>

<svelte:head><title>Library · Macro Tracker</title></svelte:head>
<main>
  <AppHeader title="Library" />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if total > 0}
    <section class="attention" aria-label="Import attention summary">
      <h2>
        {total} imported item{total === 1 ? '' : 's'} need{total === 1
          ? 's'
          : ''} attention
      </h2>
      <ul>
        {#each categories as category}{#if attentionCount(staging, category.source) > 0}
            <li>
              <a href={paths[category.source]}
                >{category.label}: {attentionCount(staging, category.source)} need
                attention</a
              >
            </li>
          {/if}{/each}
      </ul>
    </section>
  {/if}
  {#if queued > 0}<p role="status">
      {queued} recipe{queued === 1 ? '' : 's'} queued or processing in the background.
    </p>{/if}
  {#if !loaded}<p>Loading library…</p>{/if}
  <ul class="categories">
    {#each categories as category}
      <li class="card">
        <a href={paths[category.source]}><strong>{category.label}</strong></a>
        <span
          >{foods.filter((food) => food.source === category.source).length} items</span
        >
        {#if attentionCount(staging, category.source) > 0}<span class="badge"
            >{attentionCount(staging, category.source)} need attention</span
          >{/if}
      </li>
    {/each}
    <li class="card">
      <a href="/library/database"><strong>Database foods</strong></a>
      {#if databaseCount !== null}<span>{databaseCount} items</span>{/if}
    </li>
  </ul>
  <p>
    <a href="/settings/import">Import / repair from a MacroFactor workbook</a>.
    Re-import matches uniquely named foods belonging to you and preserves diary
    snapshots.
  </p>
</main>

<style>
  .attention {
    border: 1px solid var(--warning);
    border-radius: var(--radius);
    background: var(--warning-soft);
    padding: 1rem 1.25rem;
    margin-bottom: 1.5rem;
  }
  .attention h2 {
    color: var(--warning-ink);
    margin-top: 0;
  }
  .categories {
    list-style: none;
    padding: 0;
  }
  .categories li {
    display: flex;
    gap: 1rem;
    align-items: center;
    justify-content: space-between;
  }
  .badge {
    background: var(--warning);
    color: var(--on-status);
    border-radius: 999px;
    padding: 0.1rem 0.55rem;
    font-size: 0.8rem;
    font-weight: 700;
  }
</style>
