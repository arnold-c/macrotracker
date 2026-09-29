<script lang="ts">
  import { onDestroy } from 'svelte';
  import { api } from './api';
  import type { Food, Results } from './food-search';

  let { query = $bindable(''), results = $bindable<Results | null>(null),
    onSelect, onInput = () => {}, showResults = true, barcode = false, label = 'Search foods' }: {
    query: string; results: Results | null; onSelect: (food: Food) => void;
    onInput?: () => void; showResults?: boolean; barcode?: boolean; label?: string;
  } = $props();

  let error = $state('');
  let timer: ReturnType<typeof setTimeout>;
  let request = 0;
  onDestroy(() => { clearTimeout(timer); request++; });

  function search() {
    clearTimeout(timer);
    const current = ++request;
    results = null;
    error = '';
    onInput();
    if (!query.trim()) return;
    timer = setTimeout(async () => {
      try {
        const found = await api<Results>(`/foods/search?q=${encodeURIComponent(query.trim())}`);
        if (current === request) results = found;
      } catch { if (current === request) error = 'Search failed'; }
    }, 250);
  }
</script>

<label>{label} <input type="search" placeholder="Banana, eggs, protein bar…" bind:value={query} oninput={search} /></label>
{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if showResults && results}
  {#each ['custom', 'common', 'branded'] as group}
    {@const foods = results[group as keyof Results]}
    {#if foods.length}
      <section><h2>{group === 'custom' ? (barcode ? 'Barcode matches' : 'Yours') : group === 'common' ? 'Common foods' : 'Branded foods'}</h2>
        <ul>{#each foods as food (food.id)}
          <li><button type="button" class="food-result card" onclick={() => onSelect(food)}>
            <strong>{food.name}</strong><small>{food.brand || food.source}</small>
          </button></li>
        {/each}</ul>
      </section>
    {/if}
  {/each}
  {#if !results.custom.length && !results.common.length && !results.branded.length}
    <p>{barcode ? 'No barcode match. Try a name search or create a custom food.' : 'No matches. Try a different name.'}</p>
  {/if}
{/if}
