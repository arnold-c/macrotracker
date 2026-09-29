<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import AppHeader from '$lib/AppHeader.svelte';
  import FoodSearch from '$lib/FoodSearch.svelte';
  import { api } from '$lib/api';
  import type { Food, Results } from '$lib/food-search';

  type Ingredient = { food_id: string; name: string; grams: number };
  let id = $state('');
  let name = $state('');
  let cookedGrams = $state(0);
  let servings = $state(1);
  let ingredients = $state<Ingredient[]>([]);
  let query = $state('');
  let results = $state<Results | null>(null);
  let reviseHistory = $state(false);
  let busy = $state(false);
  let error = $state('');

  onMount(async () => {
    id = new URLSearchParams(window.location.search).get('edit') || '';
    if (!id) return;
    try {
      const detail = await api<{ name: string; cooked_grams: number; servings: number; ingredients: Ingredient[] }>(`/recipes/${encodeURIComponent(id)}`);
      name = detail.name; cookedGrams = detail.cooked_grams;
      servings = detail.servings; ingredients = detail.ingredients;
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not load recipe'; }
  });

  function add(food: Food) {
    ingredients = [...ingredients, { food_id: food.id, name: food.name, grams: 100 }];
    query = ''; results = null;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault(); busy = true; error = '';
    try {
      const recipe = { name: name.trim(), cooked_grams: cookedGrams, servings,
        ingredients: ingredients.map(({ food_id, grams }) => ({ food_id, portion_id: '1g', quantity: grams })) };
      if (id) {
        await api<void>(`/recipes/${encodeURIComponent(id)}`, { method: 'PUT',
          headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ...recipe, revise_history: reviseHistory }) });
      } else {
        await api<{ id: string }>('/recipes', { method: 'POST',
          headers: { 'content-type': 'application/json' }, body: JSON.stringify(recipe) });
      }
      await goto('/library');
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not save recipe'; }
    finally { busy = false; }
  }
</script>
<svelte:head><title>{id ? 'Edit' : 'Create'} recipe · Fitness Tracker</title></svelte:head>
<main><AppHeader title={id ? 'Edit recipe' : 'Create recipe'} />
  <p><a href="/library">Back to library</a></p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <form onsubmit={save}>
    <section class="card">
      <label>Recipe name <input required bind:value={name} /></label>
      <label>Cooked yield (g) <input required type="number" min="0.01" step="any" bind:value={cookedGrams} /></label>
      <label>Number of servings <input required type="number" min="0.01" step="any" bind:value={servings} /></label>
    </section>
    <section class="card"><h2>Ingredients</h2>
      {#each ingredients as ingredient, index (index)}
        <div class="measure-row"><span>{ingredient.name}</span>
          <label>Amount (g) <input type="number" min="0.01" step="any" required value={ingredient.grams}
            oninput={(event) => ingredients = ingredients.map((item, i) => i === index ? { ...item, grams: Number(event.currentTarget.value) } : item)} /></label>
          <button class="quiet" type="button" onclick={() => ingredients = ingredients.filter((_, i) => i !== index)}>Remove</button>
        </div>
      {/each}
      <FoodSearch bind:query bind:results onSelect={add} />
    </section>
    {#if id}<section class="card"><p><strong>History warning:</strong> editing a recipe normally affects only future logs. Recalculating past entries also updates historical expenditure estimates. Prior servings use the revised yield; direct gram logs stay unchanged.</p>
      <label><input type="checkbox" bind:checked={reviseHistory} /> Edit prior entries</label>
    </section>{/if}
    <button class="action" type="submit" disabled={busy || !ingredients.length}>Save recipe</button>
  </form>
</main>
