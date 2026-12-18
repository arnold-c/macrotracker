<script lang="ts">
  import { onMount } from 'svelte';
  import PortionReference from './PortionReference.svelte';
  import { api } from '../api';
  import { loadFoodDetail } from './food-detail';
  import type { Food } from './food-search';
  import { forPortion } from './nutrition';
  import {
    ingredientMacroText,
    libraryServing,
    missingRecipeMacros,
    type LibraryFoodDetail,
    type LibraryRecipeDetail,
  } from './library-view';

  let { food }: { food: Food } = $props();
  let detail = $state<LibraryFoodDetail | null>(null);
  let recipe = $state<LibraryRecipeDetail | null>(null);
  let definitions = $state<{ key: string; name: string; unit: string }[]>([]);
  let loading = $state(true);
  let error = $state('');
  const serving = $derived(detail ? libraryServing(detail, recipe) : null);
  const missing = $derived(detail ? missingRecipeMacros(detail, recipe) : []);
  const shownNutrients = $derived(
    definitions.filter((n) =>
      detail?.nutrients.some((value) => value.key === n.key),
    ),
  );
  const shown = (value: number | undefined) =>
    value === undefined ? '—' : String(Number(value.toFixed(1)));

  async function load() {
    loading = true;
    error = '';
    try {
      const [loadedFood, loadedRecipe, loadedDefinitions] = await Promise.all([
        loadFoodDetail(food.id),
        food.source === 'recipe'
          ? api<LibraryRecipeDetail>(`/recipes/${encodeURIComponent(food.id)}`)
          : Promise.resolve(null),
        api<typeof definitions>('/nutrients'),
      ]);
      detail = loadedFood;
      recipe = loadedRecipe;
      definitions = loadedDefinitions;
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not load food details';
    } finally {
      loading = false;
    }
  }
  onMount(() => {
    void load();
  });
</script>

<div class="library-food-view" aria-label={`View ${food.name}`}>
  {#if loading}<p role="status">Loading details…</p>
  {:else if error}<p class="error" role="alert">{error}</p>
    <button type="button" onclick={load}>Retry details</button>
  {:else if detail && serving}
    <h3>Nutrition</h3>
    {#if missing.length}
      <p class="error" role="alert">
        Cannot calculate recipe totals: ingredients are missing {missing
          .map((key) => definitions.find((n) => n.key === key)?.name || key)
          .join(', ')}. Use Edit to review and replace the problem ingredients.
      </p>
    {:else if shownNutrients.length}
      <div class="table-scroll">
        <table class="nutrition">
          <thead
            ><tr
              ><th>Nutrient</th><th>Per 100 g</th><th
                >{serving.label} ({shown(serving.grams)} g)</th
              ></tr
            ></thead
          >
          <tbody
            >{#each shownNutrients as nutrient (nutrient.key)}
              <tr
                ><th>{nutrient.name}</th><td
                  >{shown(forPortion(detail.nutrients, nutrient.key, 100))}
                  {nutrient.unit}</td
                >
                <td
                  >{shown(
                    forPortion(detail.nutrients, nutrient.key, serving.grams),
                  )}
                  {nutrient.unit}</td
                ></tr
              >
            {/each}</tbody
          >
        </table>
      </div>
    {:else}<p>No reported nutrition information.</p>{/if}
    {#if detail.portion_reference}<PortionReference
        reference={detail.portion_reference}
      />{/if}
    {#if recipe}
      <p>
        Makes {shown(recipe.servings)} servings; cooked yield {shown(
          recipe.cooked_grams,
        )} g.
        {recipe.nutrition_basis === 'exported'
          ? 'Nutrition is from the authoritative workbook export.'
          : 'Nutrition is ingredient-calculated.'}
      </p>
      {#if recipe.reference_url?.startsWith('https://')}<p>
          <a
            href={recipe.reference_url}
            target="_blank"
            rel="noopener noreferrer">Recipe reference URL</a
          >
        </p>{/if}
      {#if recipe.import_source?.kind === 'url' && recipe.import_source.url.startsWith('https://')}
        <p>
          Imported from <a
            href={recipe.import_source.url}
            target="_blank"
            rel="noopener noreferrer">{recipe.import_source.url}</a
          >
        </p>
      {:else if recipe.import_source?.kind === 'photo' && /^data:image\/(?:jpeg|png|webp);base64,/.test(recipe.import_source.image)}
        <details>
          <summary>Original cookbook photo</summary><img
            src={recipe.import_source.image}
            alt="Original cookbook recipe page"
          />
        </details>
      {/if}
      <h3>Ingredients</h3>
      {#if recipe.ingredients.length}
        <ul class="view-ingredients">
          {#each recipe.ingredients as ingredient, index}
            <li class:alternate={index % 2 === 1}>
              <div class="ingredient-summary">
                <span
                  ><strong>{ingredient.name}</strong> · {shown(
                    ingredient.grams,
                  )} g added</span
                >
                <span class="ingredient-macros"
                  >{ingredientMacroText(
                    ingredient.nutrients,
                    ingredient.grams,
                  )}</span
                >
              </div>
              {#if ingredient.source}<p>
                  Source: {ingredient.source.text}{ingredient.source.grams !==
                  null
                    ? ` · ${shown(ingredient.source.grams)} g originally`
                    : ''}
                </p>{/if}
            </li>
          {/each}
        </ul>
      {:else}<p>No reconstructed ingredients yet. Use Edit to add them.</p>{/if}
      {#if recipe.export_notes}<details>
          <summary>Original exported ingredient text</summary>
          <pre>{recipe.export_notes}</pre>
        </details>{/if}
    {:else if detail.portions.length}
      <h3>Serving measures</h3>
      <ul>
        {#each detail.portions as portion (portion.id)}<li>
            {portion.name} · {shown(portion.grams)} g
          </li>{/each}
      </ul>
    {/if}
  {/if}
</div>

<style>
  .library-food-view {
    border-top: 1px solid var(--hairline);
    margin-top: 1rem;
    padding-top: 1rem;
  }
  .view-ingredients {
    list-style: none;
    padding: 0;
  }
  .view-ingredients li {
    padding: 0.75rem;
    margin: 0.5rem 0;
    border: 1px solid var(--hairline);
    border-radius: var(--radius-sm);
    overflow-wrap: anywhere;
  }
  .view-ingredients li.alternate {
    background: var(--surface-2);
  }
  .ingredient-summary {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.25rem 0.75rem;
  }
  .ingredient-macros {
    font-size: 0.85rem;
  }
  .view-ingredients p {
    margin: 0.35rem 0 0;
    font-size: 0.85rem;
  }
  img {
    display: block;
    width: 100%;
    height: auto;
    max-height: 32rem;
    object-fit: contain;
  }
  pre {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
