<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import { api } from '$lib/api';
  import type { Food } from '$lib/food-search';

  let foods = $state<Food[]>([]);
  let recipes = $state<Food[]>([]);
  let error = $state('');
  onMount(async () => {
    try {
      [foods, recipes] = await Promise.all([api<Food[]>('/custom-foods'), api<Food[]>('/recipes')]);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not load library'; }
  });
</script>
<svelte:head><title>Library · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Library" />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <section><h2>Custom foods</h2><p><a href="/custom-food">Create custom food</a></p>
    {#if !foods.length}<p>No custom foods yet.</p>{/if}
    <ul>{#each foods as food (food.id)}<li class="card"><strong>{food.name}</strong> {food.brand || ''}
      <a href={`/custom-food?edit=${encodeURIComponent(food.id)}&name=${encodeURIComponent(food.name)}&brand=${encodeURIComponent(food.brand || '')}`}>Edit</a>
    </li>{/each}</ul>
  </section>
  <section><h2>Recipes</h2><p><a href="/recipe">Create recipe</a></p>
    {#if !recipes.length}<p>No recipes yet.</p>{/if}
    <ul>{#each recipes as recipe (recipe.id)}<li class="card"><strong>{recipe.name}</strong>
      <a href={`/recipe?edit=${encodeURIComponent(recipe.id)}`}>Edit</a>
    </li>{/each}</ul>
  </section>
</main>
