<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import { api } from '$lib/api';
  import type { Food } from '$lib/food-search';
  import { categories, attentionCount, editLink, stagedMass, type StagedItem } from '$lib/library';

  let foods = $state<Food[]>([]);
  let staging = $state<StagedItem[]>([]);
  let corrections = $state<Record<string, { grams: number | null; servings: number }>>({});
  let payloads = $state<Record<string, string>>({});
  let error = $state('');
  let loaded = $state(false);
  let busy = $state(false);
  let query = $state('');
  async function load() {
    try {
      const result = await api<{ foods: Food[]; staging: StagedItem[] }>('/library');
      foods = result.foods; staging = result.staging; loaded = true;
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
  async function remove(food: Food) {
    if (!confirm(`Delete ${food.name} from your library and future searches? Existing diary entries and nutrition snapshots will be preserved.`)) return;
    await change(`/library/foods/${encodeURIComponent(food.id)}`, 'DELETE');
  }
  async function change(path: string, method: string, body?: unknown) {
    busy = true; error = '';
    try {
      await api<void>(path, { method, ...(body ? { headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) } : {}) });
      await load();
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not update library'; }
    finally { busy = false; }
  }
</script>
<svelte:head><title>Library · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Library" />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <section class="card" aria-label="Import attention summary">
    <h2>Import staging</h2>
    <p>Workbook recipes and custom foods are filed in their own categories. Recipe ingredients are reconstructed in the background using Describe AI; exported nutrition is kept until you explicitly choose calculated nutrition.</p>
    <ul>{#each categories as category}<li><a href={`#staging-${category.source}`}>{category.label}: {attentionCount(staging, category.source)} need attention</a></li>{/each}</ul>
    <p role="status">{staging.filter((item) => item.state === 'pending' || item.state === 'running').length} queued or processing.</p>
    <p><a href="/settings/import">Import / repair from a MacroFactor workbook</a>. Re-import matches uniquely named foods belonging to you and preserves diary snapshots.</p>
  </section>
  {#if !loaded}<p>Loading library…</p>{/if}
  {#each categories as category}
    <section id={`staging-${category.source}`}>
      <h3>{category.label} needing attention</h3>
      {#each staging.filter((item) => item.category === category.source) as item (item.id)}
        <div class="card">
          <strong>{item.name}</strong><p>{item.state === 'running' ? 'Reconstructing ingredients…' : item.state === 'pending' ? 'Queued for ingredient reconstruction' : item.error}</p>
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
      {#if !staging.some((item) => item.category === category.source)}<p>No staged items.</p>{/if}
    </section>
  {/each}
  <label>Find in your library <input type="search" bind:value={query} /></label>
  {#each categories as category}
    <section><h2>{category.label}</h2>
      {#if category.create}<p><a href={category.create}>Create {category.source === 'recipe' ? 'recipe' : 'custom food'}</a></p>{/if}
      {#if !foods.some((food) => food.source === category.source)}<p>No {category.label.toLowerCase()} yet.</p>{/if}
      <ul>{#each foods.filter((food) => food.source === category.source && food.name.toLowerCase().includes(query.toLowerCase())) as food (food.id)}
        <li class="card"><strong>{food.name}</strong> {food.brand || ''}
          <a href={editLink(food)}>Edit</a>
          <button class="quiet" disabled={busy} onclick={() => remove(food)}>Delete</button>
        </li>
      {/each}</ul>
    </section>
  {/each}
</main>
<style>section[id] { scroll-margin-top: 2rem; } textarea { width: 100%; }</style>
