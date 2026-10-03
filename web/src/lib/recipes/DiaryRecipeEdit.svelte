<script lang="ts">
  import { json } from '$lib/api';
  import { onMount } from 'svelte';
  import { api } from '../api';
  import type { DiaryRecipe, RecipeIngredient } from '../diary/diary-recipes';
  import { modifiedCookedGrams } from '../diary/diary-recipes';
  import PortionPicker from '../foods/PortionPicker.svelte';
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';
  import MacroSummary from '../progress/MacroSummary.svelte';
  import type { Portion } from '../foods/portions';

  let {
    entryId,
    detail,
    onSaved,
    onCancel,
  }: {
    entryId: string;
    detail: DiaryRecipe;
    onSaved: () => void;
    onCancel: () => void;
  } = $props();
  type Editable = RecipeIngredient & {
    index: number;
    portions: Portion[];
    portionId: string;
    quantity: number;
  };
  let items = $state<Editable[]>([]);
  let loading = $state(true);
  let busy = $state(false);
  let error = $state('');
  let active = true;
  const grams = (item: Editable) =>
    item.quantity *
    (item.portions.find((portion) => portion.id === item.portionId)?.grams ??
      1);
  const masses = $derived(items.map(grams));
  const cookedGrams = $derived(modifiedCookedGrams(detail.recipe, masses));
  const valid = $derived(
    items.length > 0 &&
      masses.every((mass) => Number.isFinite(mass) && mass > 0) &&
      Number.isFinite(cookedGrams) &&
      cookedGrams > 0,
  );
  function total(key: string) {
    if (items.some((item) => item.nutrients[key] === undefined))
      return undefined;
    return items.reduce(
      (sum, item) => sum + (item.nutrients[key] * grams(item)) / 100,
      0,
    );
  }
  const macros = $derived({
    energy: total('energy'),
    protein: total('protein'),
    carbohydrate: total('carbohydrate'),
    fat: total('fat'),
  });

  onMount(() => {
    items = detail.recipe.ingredients.map((item, index) => ({
      ...item,
      index,
      portions: [],
      portionId: '1g',
      quantity: item.grams,
    }));
    void Promise.all(
      items.map(async (item) => {
        const food = await api<{ portions: Portion[] }>(
          `/foods/${encodeURIComponent(item.food_id)}`,
        );
        if (active) item.portions = food.portions;
      }),
    )
      .catch(() => {
        if (active)
          error =
            'Could not load ingredient servings. Close and reopen to retry.';
      })
      .finally(() => {
        if (active) loading = false;
      });
    return () => {
      active = false;
    };
  });
  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!valid || loading || busy) return;
    busy = true;
    error = '';
    try {
      await api<void>(`/diary/${encodeURIComponent(entryId)}/recipe`, {
        method: 'PUT',
        ...json({
          ingredients: items.map((item) => ({
            index: item.index,
            grams: grams(item),
          })),
        }),
      });
      onSaved();
    } catch (cause) {
      if (active)
        error =
          cause instanceof Error
            ? cause.message
            : 'Could not save one-time recipe edit';
    } finally {
      if (active) busy = false;
    }
  }
</script>

<form class="one-time-recipe" onsubmit={save} aria-label="One-time recipe edit">
  <h3>One-time edit</h3>
  <p class="muted">
    Quantities are for the currently logged amount. Only this diary entry
    changes. Nutrition is recalculated from these ingredients; the Library
    recipe stays unchanged.
  </p>
  {#if detail.recipe.nutrition_basis === 'exported'}<p class="muted">
      This recipe uses exported nutrition. The edited entry will use calculated
      ingredient nutrition instead.
    </p>{/if}
  {#if loading}<p role="status">Loading ingredient servings…</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <MacroSummary values={macros} />
  {#each items as item (item.index)}
    <section class="one-time-ingredient" aria-label={item.name}>
      <div class="ingredient-heading">
        <strong>{item.name}</strong>
        <EditDeleteAction
          kind="delete"
          danger
          ariaLabel={`Remove ${item.name} from this entry`}
          disabled={busy || loading}
          onclick={() =>
            (items = items.filter(
              (candidate) => candidate.index !== item.index,
            ))}
        />
      </div>
      <fieldset disabled={busy || loading}>
        <PortionPicker
          portions={item.portions}
          bind:portionId={item.portionId}
          bind:quantity={item.quantity}
          group={`one-time-${entryId}-${item.index}`}
        />
      </fieldset>
    </section>
  {/each}
  {#if !items.length}<p>
      Keep at least one ingredient, or remove the diary entry instead.
    </p>{/if}
  <div class="selected-actions">
    <button
      class="action compact-save"
      type="submit"
      disabled={!valid || loading || busy}
      >{busy ? 'Saving…' : 'Save one-time edit'}</button
    >
    <button class="quiet" type="button" disabled={busy} onclick={onCancel}
      >Cancel</button
    >
  </div>
</form>

<style>
  .one-time-recipe {
    width: 100%;
    border-top: 1px solid var(--hairline);
    padding-top: 0.75rem;
    cursor: default;
  }
  .one-time-ingredient {
    border-top: 1px solid var(--hairline);
    padding: 0.75rem 0;
  }
  .ingredient-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  fieldset {
    border: 0;
    padding: 0;
    margin: 0;
    min-width: 0;
  }
</style>
