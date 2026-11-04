<script lang="ts">
  import { recipeMacroDisplay } from '$lib/foods/nutrition';
  import { json } from '$lib/api';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import { onDestroy, onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { api, localDay } from '$lib/api';
  import { forPortion } from '$lib/foods/nutrition';
  import { preferredBarcodeMatch } from '$lib/foods/food-search';
  import PortionPicker from '$lib/foods/PortionPicker.svelte';
  import FoodSearch from '$lib/foods/FoodSearch.svelte';
  import LastUsed from '$lib/foods/LastUsed.svelte';
  import type { Food, Results, SearchTools } from '$lib/foods/food-search';
  import { initialPortion } from '$lib/foods/portions';
  import {
    createFoodDetailRequest,
    selectedFoodMass,
    validQuantity,
    type FoodDetail,
  } from '$lib/foods/food-detail';
  import { withReplacement } from '$lib/foods/food-replacement';
  import { clockTime } from '$lib/foods/custom-food-save';
  import DiaryQueue from '$lib/diary/DiaryQueue.svelte';
  import DiaryDateTime from '$lib/diary/DiaryDateTime.svelte';
  import {
    diaryQueue,
    diaryTime,
    logQueuedFoods,
    queuedRecipeIngredients,
  } from '$lib/diary/diary-queue';
  import AddFoodActions from '$lib/foods/AddFoodActions.svelte';
  import { writeDescribedIngredients } from '$lib/recipes/recipe-handoff';
  const detailRequest = createFoodDetailRequest();
  onDestroy(() => detailRequest.invalidate());
  let replaceId = $state('');


  let date = $state('');
  let query = $state('');
  let results = $state<Results | null>(null);
  let selected = $state<Food | null>(null);
  let detail = $state<FoodDetail | null>(null);
  let portionId = $state('');
  let quantity = $state(1);
  let time = $state('12:00');
  let busy = $state(false);
  let error = $state('');
  let scannedBarcode = $state('');
  const queued = $derived(
    $diaryQueue.items.filter((item) => item.local_date === date),
  );

  async function logQueue() {
    error = '';
    try {
      await logQueuedFoods(date);
      await goto(`/diary?date=${date}`);
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not log queued foods';
    }
  }

  /** Open the recipe editor with the queue as ingredients; the queue stays. */
  async function queueToRecipe() {
    error = '';
    try {
      writeDescribedIngredients(queuedRecipeIngredients(queued));
      await goto('/recipe');
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not create recipe';
    }
  }

  onMount(() => {
    const params = new URLSearchParams(window.location.search);
    date = params.get('date') || localDay(new Date());
    replaceId = params.get('replace') || '';
    time = params.get('time') || clockTime();
    const barcode = params.get('barcode');
    const saved = params.get('selected');
    if (saved)
      void choose({
        id: saved,
        name: params.get('name') || 'Custom food',
        brand: null,
        source: 'custom',
      });
    else if (barcode) void lookupBarcode(barcode);
  });

  async function lookupBarcode(code: string) {
    scannedBarcode = code;
    error = '';
    try {
      const matches = await api<Food[]>(
        `/foods/barcode/${encodeURIComponent(code)}`,
      );
      const preferred = preferredBarcodeMatch(matches);
      if (preferred) await choose(preferred);
      else if (!matches.length)
        await goto(
          withReplacement(
            `/custom-food?date=${encodeURIComponent(date)}&barcode=${encodeURIComponent(code)}`,
            replaceId,
            time,
          ),
        );
      else results = { custom: matches, common: [], branded: [] };
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Barcode lookup failed';
    }
  }

  function searchInput() {
    detailRequest.invalidate();
    scannedBarcode = '';
    selected = null;
    detail = null;
  }

  async function choose(food: Food) {
    selected = food;
    detail = null;
    error = '';
    try {
      const found = await detailRequest.load(food.id, { time });
      if (found && selected?.id === food.id) {
        detail = found;
        const initial = initialPortion(
          found.portions,
          found.default_portion_id,
          found.default_quantity,
        );
        portionId = initial.id;
        quantity = initial.quantity;
      }
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not load food';
    }
  }

  let portion = $derived(
    detail?.portions.find((item) => item.id === portionId),
  );
  let mass = $derived(selectedFoodMass(
    detail?.portions ?? [], portionId, quantity, { flow: 'manual' },
  ));
  const macros = recipeMacroDisplay;
  function display(value: number | undefined) {
    return value === undefined ? '—' : Number(value.toFixed(1)).toString();
  }
  async function log(event: SubmitEvent) {
    event.preventDefault();
    if (
      !selected ||
      !detail ||
      !portion ||
      !validQuantity(quantity)
    )
      return;
    const queue =
      !replaceId &&
      (event.submitter as HTMLButtonElement | null)?.value === 'queue';
    busy = true;
    error = '';
    try {
      const draft = {
        food_id: selected.id,
        portion_id: portion.id,
        quantity,
        ...diaryTime(date, time),
      };
      if (queue) {
        diaryQueue.hydrate(sessionStorage);
        diaryQueue.add([
          {
            ...draft,
            name: selected.name,
            brand: selected.brand,
            portions: detail.portions,
          },
        ]);
        selected = null;
        detail = null;
        query = '';
        results = null;
        scannedBarcode = '';
      } else {
        await api(
          replaceId ? `/diary/${encodeURIComponent(replaceId)}` : '/diary',
          {
            method: replaceId ? 'PATCH' : 'POST',
            ...json(draft),
          },
        );
        await goto(`/diary?date=${date}`);
      }
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not log food';
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Add food · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title={replaceId ? 'Replace diary food' : 'Add food'} {date} />
  {#if replaceId}<p>
      The selected food will replace the existing entry in place, preserving its
      date and time.
    </p>
    <a href={`/diary?date=${date}`}>Cancel replacement</a>
    <a href={withReplacement(`/scan?date=${date}`, replaceId, time)}
      >Barcode scan</a
    >
    <a
      href={withReplacement(
        `/custom-food?date=${date}&scan=label`,
        replaceId,
        time,
      )}>Label scan</a
    >
  {/if}
  <FoodSearch
    bind:query
    bind:results
    {time}
    autofocus
    layout="page"
    header={searchHeader}
    children={afterResults}
    onSelect={choose}
    onInput={searchInput}
    showResults={!selected}
    barcode={!!scannedBarcode}
  />
</main>

{#snippet searchHeader({ classify, classifying }: SearchTools)}
  {#if replaceId}
    {#if classify}<button
        type="button"
        class="quiet"
        disabled={classifying}
        onclick={classify}
        >{classifying
          ? 'Finding best match…'
          : 'Suggest best match with AI'}</button
      >{/if}
  {:else}
    <div class="add-food-top">
      <DiaryDateTime
        bind:date
        bind:time
        disabled={busy || $diaryQueue.busy}
      />
      <AddFoodActions
        {date}
        {time}
        queued={queued.length}
        busy={busy || $diaryQueue.busy}
        onLog={logQueue}
        onRecipe={queueToRecipe}
        {classify}
        {classifying}
      />
    </div>
  {/if}
{/snippet}

{#snippet afterResults()}
  {#if error}<p class="error" role="alert">{error}</p>
    {#if scannedBarcode && !selected}<p>
        <a
          href={withReplacement(
            `/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}`,
            replaceId,
            time,
          )}>Create food or scan its label</a
        >
      </p>{/if}
  {/if}
  {#if scannedBarcode && results && !selected && !results.custom.length && !results.common.length && !results.branded.length}
    <a
      class="action"
      href={withReplacement(
        `/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}`,
        replaceId,
        time,
      )}>Create food or scan its label for this barcode</a
    >
  {/if}
  {#if selected}
    <button
      class="quiet"
      onclick={() => {
        selected = null;
        detail = null;
      }}>← Results</button
    >
    <h2>{selected.name}</h2>
    <LastUsed foodId={selected.id} />
    {#if scannedBarcode}
      <p>
        Not the right nutrition or serving size? <a
          href={withReplacement(
            `/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}&from=${encodeURIComponent(selected.id)}&name=${encodeURIComponent(selected.name)}&brand=${encodeURIComponent(selected.brand || '')}`,
            replaceId,
            time,
          )}>Create a corrected food for this barcode</a
        >. It will be offered first next time you scan.
      </p>
    {/if}
    {#if detail}
      <form class="card" onsubmit={log}>
        <PortionPicker
          portions={detail.portions}
          bind:portionId
          bind:quantity
        />
        <h3>Nutrition preview</h3>
        <p>
          Values from {selected.source === 'custom'
            ? 'your custom food'
            : selected.source === 'off'
              ? 'Open Food Facts'
              : selected.source.toUpperCase()}. Confirm the label before
          logging.
        </p>
        <table class="nutrition">
          <thead
            ><tr
              ><th>Nutrient</th><th>Per 100 g</th><th>For {display(mass)} g</th
              ></tr
            ></thead
          >
          <tbody
            >{#each macros as macro}
              <tr
                ><th>{macro.label}</th><td
                  >{display(
                    detail.nutrients.find((n) => n.key === macro.key)
                      ?.amount_per_100g,
                  )}
                  {macro.unit}</td
                >
                <td
                  >{display(forPortion(detail.nutrients, macro.key, mass))}
                  {macro.unit}</td
                ></tr
              >
            {/each}</tbody
          >
        </table>
        <details>
          <summary>All reported nutrients</summary>
          <ul>
            {#each detail.nutrients as nutrient}
              <li>
                {nutrient.key}: {display(nutrient.amount_per_100g)} per 100 g · {display(
                  forPortion(detail.nutrients, nutrient.key, mass),
                )} for {display(mass)} g
              </li>
            {/each}
          </ul>
        </details>
        <div class="logging-actions">
          <button
            class="action"
            type="submit"
            value="log"
            disabled={busy || $diaryQueue.busy || !portion}
            >{replaceId ? 'Replace food' : 'Log'}</button
          >
          {#if !replaceId}<button
              class="action queue-action"
              type="submit"
              value="queue"
              disabled={busy || $diaryQueue.busy || !portion}>Queue</button
            >{/if}
        </div>
      </form>
    {:else}<p>Loading food…</p>{/if}
  {/if}
  {#if !replaceId && date}
    <DiaryQueue {date} actions={false} />
  {/if}
{/snippet}

<style>
  .add-food-top {
    display: flex;
    align-items: flex-end;
    gap: 0.5rem;
    margin-bottom: 0.25rem;
  }
  .add-food-top :global(.diary-date-time) {
    flex: 1;
    flex-wrap: nowrap;
    gap: 0.5rem;
    min-width: 0;
    margin: 0;
  }
  .add-food-top :global(.diary-date-time label) {
    flex: 1;
  }
  .add-food-top :global(.diary-date-time input) {
    max-width: none;
  }
  .logging-actions {
    display: flex;
    gap: 0.75rem;
  }
  .logging-actions .action {
    flex: 1;
    min-width: 0;
    width: auto;
    border-radius: 0;
  }
  .queue-action {
    background: var(--paper);
    color: var(--ink);
  }
  .queue-action:hover {
    background: var(--surface);
  }
</style>
