<script lang="ts">
  import {
    writeDescribedIngredients,
    readRecipeDraft,
    clearRecipeDraft,
  } from '$lib/recipes/recipe-handoff';
  import {
    createFoodDetailRequests,
    selectedFoodMass,
    validQuantity,
  } from '$lib/foods/food-detail';
  import type { Portion } from '$lib/foods/portions';
  import { json } from '$lib/api';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import DiaryDateTime from '$lib/diary/DiaryDateTime.svelte';
  import { diaryTime } from '$lib/diary/diary-queue';
  import { onDestroy, onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { api, ApiError, localDay } from '$lib/api';
  import PortionPicker from '$lib/foods/PortionPicker.svelte';
  import IngredientCopy from '$lib/recipes/IngredientCopy.svelte';
  import PortionReference from '$lib/foods/PortionReference.svelte';
  import {
    describedSelection,
    selectedMeasure,
    type CopySelection,
    type PortionReference as Reference,
  } from '$lib/foods/serving-lookup';
  import FoodSearch from '$lib/foods/FoodSearch.svelte';
  import LastUsed from '$lib/foods/LastUsed.svelte';
  import AiWorking from '$lib/ai/AiWorking.svelte';
  import AiTrace from '$lib/ai/AiTrace.svelte';
  import {
    classifierLabel,
    failureTrace,
    type ClassifierReport,
    type AiTrace as RequestTrace,
  } from '$lib/ai/ai-diagnostics';
  import type { Food, Results } from '$lib/foods/food-search';
  import {
    describedIngredient,
    type DescribedSource,
  } from '$lib/recipes/described-ingredient';
  import {
    forPortion,
    recipeMacroDisplay,
    type NutrientPer100g,
  } from '$lib/foods/nutrition';
  import {
    matchingLine,
    referenceLines,
    type RecipeReference,
  } from '$lib/recipes/recipe-reference';

  interface Proposal extends DescribedSource {
    search: string;
    amount: number;
    unit: string;
    matches: Food[];
    classifier?: ClassifierReport;
    parsing?: RequestTrace;
  }
  interface Row extends Proposal {
    id: string;
    foodId: string;
    selectedFood: Food | null;
    portions: Portion[];
    nutrients: NutrientPer100g[];
    portionId: string;
    quantity: number;
    include: boolean;
    lookup: string;
    results: Results | null;
    searching: boolean;
    portionReference: Reference | null;
  }

  let date = $state('');
  let time = $state('12:00');
  let text = $state('');
  let rows = $state<Row[]>([]);
  const details = createFoodDetailRequests<Row>();
  onDestroy(() => details.invalidate());
  let busy = $state(false);
  let proposing = $state(false);
  let error = $state('');
  let parsing = $state<RequestTrace | null>(null);
  let logged = $state(0);
  let recipeMode = $state(false);
  let reference = $state<RecipeReference | null>(null);
  let draft = $state({
    name: '',
    servings: 1,
    cookedGrams: 0,
    yieldEdited: false,
    stagingId: '',
    ingredients: [] as {
      food_id: string;
      grams: number;
      source?: { text: string; grams: number | null } | null;
    }[],
  });
  const lines = $derived(
    reference ? referenceLines(reference.ingredients) : [],
  );

  onMount(() => {
    recipeMode = new URLSearchParams(location.search).has('recipe');
    if (recipeMode) {
      try {
        const stored = readRecipeDraft();
        const original = stored.original as RecipeReference | undefined;
        if (original?.ingredients) {
          draft = {
            name: stored.name || '',
            servings: stored.servings || 1,
            cookedGrams: stored.cookedGrams || 0,
            yieldEdited: !!stored.yieldEdited,
            stagingId: stored.stagingId || '',
            ingredients: stored.ingredients || [],
          };
          reference = original;
          if (!text) text = referenceLines(original.ingredients).join('\n');
        }
      } catch {
        /* no reference available */
      }
    }
    date =
      new URLSearchParams(location.search).get('date') || localDay(new Date());
    const now = new Date();
    time =
      new URLSearchParams(location.search).get('time') ||
      `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
    if (
      recipeMode &&
      new URLSearchParams(location.search).has('auto') &&
      text.trim()
    )
      void propose();
  });

  function nutrition(
    nutrients: NutrientPer100g[],
    key: string,
    grams: number,
    unit: string,
  ) {
    const value = forPortion(nutrients, key, grams);
    return value === undefined
      ? 'Not reported'
      : `${Number(value.toFixed(1))} ${unit}`;
  }

  function rowGrams(row: Row) {
    return selectedFoodMass(row.portions, row.portionId, row.quantity, {
      flow: 'described',
    });
  }
  function updatedTotal(key: string) {
    return rows
      .filter((row) => row.include)
      .reduce(
        (sum, row) =>
          sum + (forPortion(row.nutrients, key, rowGrams(row)) ?? 0),
        0,
      );
  }
  const shown = (value: number | undefined) =>
    value === undefined ? '—' : String(Number(value.toFixed(1)));

  async function select(row: Row, food: Food) {
    row.foodId = food.id;
    row.selectedFood = food;
    row.portions = [];
    row.nutrients = [];
    row.portionId = '';
    row.portionReference = null;
    row.searching = false;
    try {
      const detail = await details.load(row, food.id);
      if (!detail || row.foodId !== food.id) return false;
      row.portions = detail.portions;
      row.nutrients = detail.nutrients;
      row.portionReference = detail.portion_reference;
      const suggested = describedSelection(detail.portions, {
        quantity: row.amount,
        label: row.unit,
      });
      row.portionId = suggested?.portionId || detail.default_portion_id;
      row.quantity = suggested?.quantity ?? row.amount;
      return true;
    } catch {
      error = `Could not load portions for ${food.name}. Try replacing it.`;
      return false;
    }
  }

  async function useCustomCopy(
    row: Row,
    food: { id: string; name: string; brand: string | null },
    selection?: CopySelection,
  ) {
    if (!row.selectedFood) return;
    const grams = rowGrams(row);
    const selected = await select(row, {
      ...row.selectedFood, ...food, source: 'custom',
    });
    if (!selected) return;
    if (row.foodId !== food.id) return;
    const portion = row.portions.find((item) => item.id === row.portionId);
    if (selection) {
      row.portionId = selection.portionId;
      row.quantity = selection.quantity;
    } else if (portion && grams > 0) row.quantity = grams / portion.grams;
  }

  async function propose(event?: SubmitEvent) {
    event?.preventDefault();
    busy = true;
    proposing = true;
    error = '';
    details.invalidate();
    rows = [];
    parsing = null;
    try {
      const proposals = await api<Proposal[]>('/describe', {
        method: 'POST',
        ...json({ text }),
      });
      parsing = proposals[0]?.parsing || null;
      rows = proposals.map((p) => ({
        ...p,
        id: crypto.randomUUID(),
        foodId: '',
        selectedFood: null,
        portions: [],
        nutrients: [],
        portionId: '',
        quantity: p.amount,
        include: true,
        lookup: p.search,
        results: null,
        searching: !p.matches.length,
        portionReference: null,
      }));
      await Promise.all(
        rows.map((row) =>
          row.matches.length ? select(row, row.matches[0]) : Promise.resolve(),
        ),
      );
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not describe food';
      parsing = cause instanceof ApiError ? failureTrace(cause.details) : null;
    } finally {
      proposing = false;
      busy = false;
    }
  }

  function selectedRows() {
    const selected = rows.filter((row) => row.include);
    if (
      !selected.length ||
      selected.some(
        (row) =>
          !row.foodId ||
          !row.portions.some((portion) => portion.id === row.portionId) ||
          !validQuantity(row.quantity),
      )
    ) {
      error = 'Choose a food and a valid amount for each included item.';
      return null;
    }
    return selected;
  }

  async function createRecipe() {
    const selected = selectedRows();
    if (!selected) return;
    writeDescribedIngredients(
        selected.map((row) =>
          describedIngredient(
            row,
            {
              id: row.foodId,
              name: row.selectedFood?.name || row.search,
              brand: row.selectedFood?.brand ?? null,
            },
            rowGrams(row),
          ),
        ),
      );
    await goto('/recipe');
  }

  /** Staged-recipe rebuilds are saved here, without another review page. */
  async function saveRecipe() {
    const selected = selectedRows();
    if (!selected) return;
    const added = selected.map((row) =>
      describedIngredient(
        row,
        {
          id: row.foodId,
          name: row.selectedFood?.name || row.search,
          brand: row.selectedFood?.brand ?? null,
        },
        rowGrams(row),
      ),
    );
    const all = [...draft.ingredients, ...added];
    const yieldGrams =
      draft.yieldEdited && draft.cookedGrams > 0
        ? draft.cookedGrams
        : all.reduce((sum, item) => sum + item.grams, 0);
    if (!draft.name.trim() || !(draft.servings > 0) || !(yieldGrams > 0)) {
      error = 'Enter a recipe name, servings and cooked yield.';
      return;
    }
    busy = true;
    error = '';
    try {
      await api('/recipes', {
        method: 'POST',
        ...json({
          name: draft.name.trim(),
          cooked_grams: yieldGrams,
          servings: draft.servings,
          ingredients: all.map((item) => ({
            food_id: item.food_id,
            portion_id: '1g',
            quantity: item.grams,
            source: item.source ?? null,
          })),
        }),
      });
      clearRecipeDraft();
      if (draft.stagingId)
        await api<void>(
          `/library/staging/${encodeURIComponent(draft.stagingId)}`,
          { method: 'DELETE' },
        );
      await goto('/library/recipes');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not save recipe';
    } finally {
      busy = false;
    }
  }

  async function confirm() {
    const selected = selectedRows();
    if (!selected) return;
    let when: ReturnType<typeof diaryTime>;
    try {
      when = diaryTime(date, time);
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Choose a valid date and time.';
      return;
    }
    busy = true;
    error = '';
    for (const row of selected) {
      try {
        await api('/diary', {
          method: 'POST',
          ...json({
            food_id: row.foodId,
            portion_id: row.portionId,
            quantity: row.quantity,
            ...when,
          }),
        });
        rows = rows.filter((item) => item.id !== row.id);
        logged++;
      } catch {
        error = `Could not log ${row.search}. ${logged} item(s) already logged; retry only the remaining items.`;
        break;
      }
    }
    busy = false;
    if (!error) await goto(`/diary?date=${date}`);
  }
</script>

<svelte:head><title>Describe food · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Describe food" {date} />
  {#if !recipeMode}<DiaryDateTime bind:date bind:time disabled={busy} />{/if}
  <p>
    {recipeMode
      ? 'Describe recipe ingredients. Review each match and amount before adding them to your recipe.'
      : 'Describe what you ate. AI suggests matches; check every food and portion before logging.'}
  </p>
  <form onsubmit={propose}>
    <label class="description-field"
      >What did you eat?
      <!-- Cursor in the description on arrival; SvelteKit focuses autofocus
           elements after client-side navigation too. -->
      <!-- svelte-ignore a11y_autofocus -->
      <textarea
        autofocus
        bind:value={text}
        rows="8"
        maxlength="2000"
        required
        placeholder="Two eggs, a slice of sourdough with butter…"></textarea>
    </label>
    <button class="action" disabled={busy} type="submit"
      >{proposing ? 'Working…' : 'Find foods'}</button
    >
  </form>
  {#if proposing}<AiWorking
      label="Parsing your description and checking food matches…"
    />
    <p>
      <small
        >Food decisions run up to three at a time. Each request can take up to
        45 seconds; a fallback may add another attempt.</small
      >
    </p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if parsing}<AiTrace trace={parsing} label="Text parsing" />{/if}
  {#if rows.length}
    <h2>Review each item</h2>
    {#each rows as row (row.id)}
      <section class="card">
        <label
          ><input type="checkbox" bind:checked={row.include} />
          {row.amount}
          {row.unit}
          {row.search}</label
        >
        <p class="called-for">
          You described: <strong>{row.source_text}</strong>
        </p>
        <p
          class:error={row.classifier?.status === 'failed' ||
            row.classifier?.status === 'unavailable'}
        >
          {classifierLabel(row.classifier, row.foodId)}
        </p>
        {#if row.classifier?.trace}<AiTrace
            trace={row.classifier.trace}
            label="Food decision"
          />{/if}
        {#if row.include}
          {#if row.selectedFood}
            <p>
              Matched: <strong>{row.selectedFood.name}</strong>
              <small>{row.selectedFood.brand || row.selectedFood.source}</small>
            </p>
            {#if reference}
              {@const line = matchingLine(
                lines,
                row.search,
                rows.indexOf(row),
                rows.length,
              )}
              <p class="called-for">
                Recipe called for: <strong
                  >{line ?? 'no matching imported line found'}</strong
                >
              </p>
            {/if}
            <LastUsed foodId={row.selectedFood.id} />
            <button
              type="button"
              class="quiet"
              onclick={() => {
                row.searching = !row.searching;
                row.results = null;
              }}
            >
              {row.searching ? 'Cancel replacement' : 'Replace food'}
            </button>
          {:else}<p>
              No catalogue match yet. Search below or exclude this item.
            </p>{/if}
          {#if row.searching}
            {#if row.matches.length}<details>
                <summary>Suggested matches</summary>
                {#each row.matches as match (match.id)}
                  <button type="button" onclick={() => select(row, match)}
                    >{match.name} · {match.brand || match.source}<LastUsed
                      foodId={match.id}
                    /></button
                  >
                {/each}
              </details>{/if}
            <FoodSearch
              bind:query={row.lookup}
              bind:results={row.results}
              label="Search foods to replace this item"
              onSelect={(food) => select(row, food)}
            />
          {/if}
          {#if row.selectedFood}
            {#if row.portions.length}
              <PortionPicker
                portions={row.portions}
                group={`describe-${row.id}`}
                bind:portionId={row.portionId}
                bind:quantity={row.quantity}
              />
              {@const portion = row.portions.find(
                (item) => item.id === row.portionId,
              )}
              {#if portion && Number.isFinite(row.quantity) && row.quantity > 0}
                {@const grams = portion.grams * row.quantity}
                <details open>
                  <summary
                    >Nutrition for selected amount · {Number(grams.toFixed(1))} g</summary
                  >
                  <p>
                    Values for {row.quantity} × {portion.name} of {row
                      .selectedFood.name} ({Number(grams.toFixed(1))} g):
                  </p>
                  <ul>
                    <li>
                      Calories: {nutrition(
                        row.nutrients,
                        'energy',
                        grams,
                        'kcal',
                      )}
                    </li>
                    <li>
                      Protein: {nutrition(row.nutrients, 'protein', grams, 'g')}
                    </li>
                    <li>
                      Carbs: {nutrition(
                        row.nutrients,
                        'carbohydrate',
                        grams,
                        'g',
                      )}
                    </li>
                    <li>Fat: {nutrition(row.nutrients, 'fat', grams, 'g')}</li>
                  </ul>
                </details>
              {/if}
            {:else}<p>Loading nutrition and portions…</p>{/if}
            {#if row.portionReference}<PortionReference
                reference={row.portionReference}
              />{/if}
            {#if recipeMode && row.portions.length}
              {#if !describedSelection( row.portions, { quantity: row.amount, label: row.unit } )}
                <p class="error">
                  The matched food has no equivalent for {row.unit}. The
                  selected portion above is a fallback, not the described
                  measure. Add a measure below or adjust it manually.
                </p>
              {/if}
              {#key row.foodId}
                <IngredientCopy
                  foodId={row.foodId}
                  foodName={row.selectedFood.name}
                  existingReference={row.portionReference}
                  existingPortions={row.portions}
                  requestedMeasure={row.portionReference
                    ? selectedMeasure(row.portions, row.portionId, row.quantity)
                    : { quantity: row.amount, label: row.unit }}
                  onCreated={(food, selection) =>
                    useCustomCopy(row, food, selection)}
                />
              {/key}
            {/if}
          {/if}
        {/if}
      </section>
    {/each}
    {#if reference}
      <section class="card" aria-label="Original versus updated nutrition">
        <h2>Original vs. updated nutrition</h2>
        <label>Recipe name <input bind:value={draft.name} /></label>
        <label
          >Number of servings <input
            type="number"
            min="0.01"
            step="any"
            bind:value={draft.servings}
          /></label
        >
        <label
          >Cooked yield (g) <input
            type="number"
            min="0.01"
            step="any"
            bind:value={draft.cookedGrams}
            oninput={() => (draft.yieldEdited = true)}
          /></label
        >
        <p>
          Original is the imported MacroFactor breakdown ({reference.servings} serving{reference.servings ===
          1
            ? ''
            : 's'}). Updated is the sum of the included items above.
        </p>
        <div class="table-scroll">
          <table>
            <thead
              ><tr
                ><th></th><th colspan="2">Whole dish</th><th colspan="2"
                  >Per serving</th
                ></tr
              >
              <tr
                ><th>Nutrient</th><th>Original</th><th>Updated</th><th
                  >Original</th
                ><th>Updated</th></tr
              ></thead
            ><tbody>
              {#each recipeMacroDisplay as macro}
                {@const original = reference.nutrients[macro.key]}
                {@const updated = updatedTotal(macro.key)}
                <tr
                  ><th>{macro.label} ({macro.unit})</th><td
                    >{shown(original)}</td
                  ><td>{shown(updated)}</td>
                  <td
                    >{shown(
                      original === undefined
                        ? undefined
                        : original / reference.servings,
                    )}</td
                  ><td>{shown(updated / reference.servings)}</td></tr
                >
              {/each}
            </tbody>
          </table>
        </div>
        <p>
          <small
            >Unreported nutrients on a matched food count as 0 in the updated
            column. A recipe built manually uses the updated (calculated)
            values.</small
          >
        </p>
      </section>
    {/if}
    {#if reference}
      <button class="action" disabled={busy} onclick={saveRecipe}
        >Save recipe</button
      >
    {:else if recipeMode}
      <button class="action" disabled={busy} onclick={createRecipe}
        >Add selected to recipe</button
      >
    {:else}
      <button class="action" disabled={busy} onclick={confirm}
        >Confirm and log selected</button
      >
      <button class="recipe-option" disabled={busy} onclick={createRecipe}
        >Create recipe from selected items</button
      >
    {/if}
  {/if}
</main>

<style>
  .recipe-option {
    display: block;
    width: 100%;
    margin-top: 0.75rem;
    padding: 0.75rem 1rem;
    border: 1px solid var(--ink);
    border-radius: 0;
    background: transparent;
    color: var(--ink);
    font-size: 0.85rem;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .recipe-option:hover:not(:disabled),
  .recipe-option:focus-visible {
    background: var(--tint);
  }
</style>
