<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import AppHeader from '$lib/AppHeader.svelte';
  import FoodSearch from '$lib/FoodSearch.svelte';
  import { api } from '$lib/api';
  import type { Food, Results } from '$lib/food-search';
  import { readPhoto } from '$lib/photo';
  import { forPortion, type NutrientPer100g } from '$lib/nutrition';

  type Ingredient = { food_id: string; name: string; grams: number; text?: string;
    matches: Food[]; lookup: string; results: Results | null };
  type Proposal = { name: string; servings: number; ingredients: { text: string; search: string;
    grams: number; matches: Food[] }[] };
  let id = $state('');
  let name = $state('');
  let cookedGrams = $state(0);
  let yieldEdited = $state(false);
  let servings = $state(1);
  let ingredients = $state<Ingredient[]>([]);
  let query = $state('');
  let results = $state<Results | null>(null);
  let reviseHistory = $state(false);
  let busy = $state(false);
  let error = $state('');
  let url = $state('');
  let importNotice = $state('');
  let showIngredientNutrition = $state(false);
  let nutrition = $state<Record<string, NutrientPer100g[]>>({});
  const pendingNutrition = new Set<string>();
  const macros = [
    { key: 'energy', label: 'Calories', unit: 'kcal' },
    { key: 'protein', label: 'Protein', unit: 'g' },
    { key: 'carbohydrate', label: 'Carbs', unit: 'g' },
    { key: 'fat', label: 'Fat', unit: 'g' }
  ];
  function display(value: number | undefined) {
    return value === undefined ? '—' : Number(value.toFixed(1)).toString();
  }
  async function loadNutrition(foodId: string) {
    if (nutrition[foodId] || pendingNutrition.has(foodId)) return;
    pendingNutrition.add(foodId);
    try {
      const detail = await api<{ nutrients: NutrientPer100g[] }>(`/foods/${encodeURIComponent(foodId)}`);
      nutrition = { ...nutrition, [foodId]: detail.nutrients };
    } catch { error = 'Could not load ingredient nutrition'; }
    finally { pendingNutrition.delete(foodId); }
  }
  $effect(() => {
    if (!yieldEdited) cookedGrams = ingredients.reduce((total, item) => total + (Number(item.grams) || 0), 0);
  });
  $effect(() => {
    if (showIngredientNutrition) {
      for (const ingredient of ingredients) if (ingredient.food_id) void loadNutrition(ingredient.food_id);
    }
  });

  onMount(async () => {
    id = new URLSearchParams(window.location.search).get('edit') || '';
    if (!id) {
      const draft = sessionStorage.getItem('recipe-from-diary');
      if (draft) {
        sessionStorage.removeItem('recipe-from-diary');
        try {
          const items = JSON.parse(draft) as { food_id: string; name: string; grams: number }[];
          ingredients = items.map((item) => ({ ...item, matches: [], lookup: '', results: null }));
          importNotice = 'Review ingredient weights and adjust the cooked yield if needed.';
        } catch { error = 'Could not read the selected diary items'; }
      }
      return;
    }
    try {
      const detail = await api<{ name: string; cooked_grams: number; servings: number; ingredients: Ingredient[] }>(`/recipes/${encodeURIComponent(id)}`);
      yieldEdited = true;
      name = detail.name; cookedGrams = detail.cooked_grams;
      servings = detail.servings; ingredients = detail.ingredients.map((item) =>
        ({ ...item, matches: [], lookup: '', results: null }));
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not load recipe'; }
  });

  function applyProposal(proposal: Proposal) {
    name = proposal.name;
    servings = proposal.servings || 1;
    ingredients = proposal.ingredients.map((item) => ({
      food_id: item.matches[0]?.id || '', name: item.matches[0]?.name || '', grams: item.grams,
      text: item.text, matches: item.matches, lookup: item.search, results: null
    }));
    importNotice = 'Review each catalogue match and weight. Adjust the cooked yield if needed.';
  }

  async function importUrl(event: SubmitEvent) {
    event.preventDefault(); busy = true; error = ''; importNotice = '';
    try {
      const proposal = await api<Proposal>('/recipes/import-url', { method: 'POST',
        headers: { 'content-type': 'application/json' }, body: JSON.stringify({ url }) });
      applyProposal(proposal);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not import recipe'; }
    finally { busy = false; }
  }

  async function importPhoto(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    busy = true; error = ''; importNotice = '';
    try {
      const image = await readPhoto(file);
      const proposal = await api<Proposal>('/recipes/import-photo', { method: 'POST',
        headers: { 'content-type': 'application/json' }, body: JSON.stringify({ image }) });
      applyProposal(proposal);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not read cookbook photo'; }
    finally { busy = false; input.value = ''; }
  }

  function selectIngredient(index: number, food: Food) {
    ingredients = ingredients.map((item, i) => i === index ? { ...item, food_id: food.id, name: food.name, results: null } : item);
  }

  function add(food: Food) {
    ingredients = [...ingredients, { food_id: food.id, name: food.name, grams: 100,
      matches: [], lookup: '', results: null }];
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
  {#if !id}<form class="card" onsubmit={importUrl}>
    <label>Import recipe URL (HTTPS) <input type="url" required bind:value={url} placeholder="https://example.com/recipe" /></label>
    <button type="submit" class="quiet" disabled={busy}>{busy ? 'Reading…' : 'Read recipe'}</button>
    <p>Structured recipe data is used first. AI is only used if the page has no usable recipe data. Nothing is saved yet.</p>
  </form>
  <section class="card"><label>Or photograph a cookbook recipe page (JPEG, PNG or WebP)
    <input type="file" accept="image/jpeg,image/png,image/webp" capture="environment" onchange={importPhoto} disabled={busy} />
  </label><p>AI extracts an editable draft. Check the matches and weigh the ingredients; no recipe is saved until you submit below.</p></section>{/if}
  {#if importNotice}<p role="status">{importNotice}</p>{/if}
  <form onsubmit={save}>
    <section class="card">
      <label>Recipe name <input required bind:value={name} /></label>
      <label>Cooked yield (g) <input required type="number" min="0.01" step="any" bind:value={cookedGrams} oninput={() => yieldEdited = true} /></label>
      <p>Defaults to the sum of ingredient weights; adjust for cooking losses or gains.</p>
      <label>Number of servings <input required type="number" min="0.01" step="any" bind:value={servings} /></label>
    </section>
    <section class="card"><h2>Ingredients</h2>
      <label><input type="checkbox" bind:checked={showIngredientNutrition} /> Show ingredient nutrition</label>
      {#each ingredients as ingredient, index (index)}
        <div class="measure-row"><div>
          {#if ingredient.text}<p>From recipe: {ingredient.text}</p>{/if}
          <span>{ingredient.name || 'No catalogue match — search below'}</span>
          {#if showIngredientNutrition && ingredient.food_id}
            {#if nutrition[ingredient.food_id]}
              <table class="nutrition"><thead><tr><th>Nutrient</th><th>Per 100 g</th><th>For {display(ingredient.grams)} g</th></tr></thead>
                <tbody>{#each macros as macro}
                  <tr><th>{macro.label}</th>
                    <td>{display(forPortion(nutrition[ingredient.food_id], macro.key, 100))} {macro.unit}</td>
                    <td>{display(forPortion(nutrition[ingredient.food_id], macro.key, ingredient.grams))} {macro.unit}</td></tr>
                {/each}</tbody>
              </table>
            {:else}<p>Loading nutrition…</p>{/if}
          {/if}
          {#if ingredient.matches?.length}
            <label>Matched food <select value={ingredient.food_id} onchange={(event) => {
              const food = ingredient.matches?.find((match) => match.id === event.currentTarget.value);
              if (food) selectIngredient(index, food);
            }}>
              {#each ingredient.matches as match (match.id)}<option value={match.id}>{match.name} · {match.brand || match.source}</option>{/each}
            </select></label>
          {/if}
          {#if ingredient.text}
            <FoodSearch bind:query={ingredient.lookup} bind:results={ingredient.results}
              label="Find a different ingredient" onSelect={(food) => selectIngredient(index, food)} />
          {/if}</div>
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
    <button class="action" type="submit" disabled={busy || !ingredients.length || ingredients.some((item) => !item.food_id || !Number.isFinite(item.grams) || item.grams <= 0)}>Save recipe</button>
  </form>
</main>
