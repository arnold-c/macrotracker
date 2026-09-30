<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import { api } from '$lib/api';
  import type { Food } from '$lib/food-search';
  import { categories, attentionCount, editLink, stagedMass, type StagedItem } from '$lib/library';

  let { source }: { source: 'recipe' | 'custom' | 'import' } = $props();
  const category = $derived(categories.find((c) => c.source === source)!);
  let foods = $state<Food[]>([]);
  let staging = $state<StagedItem[]>([]);
  let corrections = $state<Record<string, { grams: number | null; servings: number }>>({});
  let payloads = $state<Record<string, string>>({});
  let error = $state('');
  let loaded = $state(false);
  let busy = $state(false);
  let query = $state('');
  const mine = $derived(staging.filter((item) => item.category === source));
  const attention = $derived(attentionCount(staging, source));

  async function load() {
    try {
      const result = await api<{ foods: Food[]; staging: StagedItem[] }>('/library');
      foods = result.foods.filter((food) => food.source === source);
      staging = result.staging; loaded = true;
      for (const item of staging) {
        if (!corrections[item.id]) corrections[item.id] = stagedMass(item);
        if (!payloads[item.id]) payloads[item.id] = JSON.stringify(JSON.parse(item.payload), null, 2);
      }
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not load library'; }
  }
  onMount(() => {
    void load();
    const timer = setInterval(() => { if (!busy) void load(); }, 5000);
    return () => clearInterval(timer);
  });
  async function change(path: string, method: string, body?: unknown) {
    busy = true; error = '';
    try {
      await api<void>(path, { method, ...(body ? { headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) } : {}) });
      await load();
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not update library'; }
    finally { busy = false; }
  }
  async function remove(food: Food) {
    if (!confirm(`Delete ${food.name} from your library and future searches? Existing diary entries and nutrition snapshots will be preserved.`)) return;
    await change(`/library/foods/${encodeURIComponent(food.id)}`, 'DELETE');
  }
</script>
<svelte:head><title>{category.label} · Library · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title={category.label} />
  <p><a href="/library">Back to library</a></p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if attention > 0 || mine.length}
    <section class="attention" aria-label={`${category.label} needing attention`}>
      <h2>{attention} need{attention === 1 ? 's' : ''} attention</h2>
      {#if mine.length > attention}<p role="status">{mine.length - attention} queued or processing.</p>{/if}
      {#each mine as item (item.id)}
        <div class="card">
          <strong>{item.name}</strong>
          <p>{item.state === 'running' ? 'Reconstructing ingredients…' : item.state === 'pending' ? 'Queued for ingredient reconstruction' : item.error}</p>
          {#if item.food_id}
            <a href={editLink({ id: item.food_id, source: item.category })}>Review / edit</a>
          {:else}
            <label>Exported {item.category === 'recipe' ? 'cooked' : 'serving'} mass (g)
              <input type="number" min="0.01" step="any" bind:value={corrections[item.id].grams} /></label>
            <label>{item.category === 'recipe' ? 'Number of servings' : 'Serving quantity'}
              <input type="number" min="0.01" step="any" bind:value={corrections[item.id].servings} /></label>
            <details><summary>Correct exported name, nutrients or ingredient text (advanced)</summary>
              <label>Exported row JSON <textarea rows="12" bind:value={payloads[item.id]}></textarea></label>
              <p>Keep the category unchanged. Mass and quantity fields above take precedence.</p>
            </details>
          {/if}
          {#if item.state === 'needs_review'}
            <button disabled={busy} onclick={() => change(`/library/staging/${encodeURIComponent(item.id)}/retry`, 'POST', item.food_id ? {} : { ...corrections[item.id], payload: payloads[item.id] })}>{item.food_id ? 'Retry AI reconstruction' : 'Apply correction / retry import'}</button>
            {#if !item.food_id}<button disabled={busy} onclick={() => { if (confirm(`Discard staged import ${item.name}?`)) void change(`/library/staging/${encodeURIComponent(item.id)}`, 'DELETE'); }}>Discard</button>{/if}
          {/if}
        </div>
      {/each}
    </section>
  {/if}
  {#if !loaded}<p>Loading…</p>{/if}
  <section>
    <h2>All {category.label.toLowerCase()} ({foods.length})</h2>
    {#if category.create}<p><a href={category.create}>Create {source === 'recipe' ? 'recipe' : 'custom food'}</a></p>{/if}
    <label>Find <input type="search" bind:value={query} /></label>
    {#if loaded && !foods.length}<p>No {category.label.toLowerCase()} yet.</p>{/if}
    <ul>{#each foods.filter((food) => food.name.toLowerCase().includes(query.toLowerCase())) as food (food.id)}
      <li class="card"><strong>{food.name}</strong> {food.brand || ''}
        <a href={editLink(food)}>Edit</a>
        <button class="quiet" disabled={busy} onclick={() => remove(food)}>Delete</button>
      </li>
    {/each}</ul>
  </section>
</main>
<style>
  textarea { width: 100%; }
  .attention { border: 2px solid #d9730d; background: #fff1e0; padding: 1rem; margin-bottom: 1.5rem; }
  .attention h2 { color: #8a3f00; margin-top: 0; }
</style>
