<script lang="ts">
  import { json } from '$lib/api';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import { onDestroy, onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { api, localDay } from '$lib/api';
  import { preferredBarcodeMatch } from '$lib/foods/food-search';
  import FoodSearch from '$lib/foods/FoodSearch.svelte';
  import FoodLogSheet from '$lib/foods/FoodLogSheet.svelte';
  import { isMobileViewport } from '$lib/ui/viewport';
  import type { Food, Results, SearchTools } from '$lib/foods/food-search';
  import {
    createFoodDetailRequest,
    loadFoodDetail,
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
    queuedFood,
    queuedRecipeIngredients,
    type QueuedFood,
  } from '$lib/diary/diary-queue';
  import AddFoodActions from '$lib/foods/AddFoodActions.svelte';
  import RecentFoods from '$lib/foods/RecentFoods.svelte';
  import {
    loadRecentFoods,
    offeredAmount,
    type Offer,
    type RecentFood,
  } from '$lib/foods/recent-foods';
  import { swipe } from '$lib/ui/swipe';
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
  let search: FoodSearch;
  let keypadProxy: HTMLInputElement;
  let focusQuantity = $state(false);
  const queued = $derived(
    $diaryQueue.items.filter((item) => item.local_date === date),
  );
  let recent = $state<RecentFood[] | null>(null);
  let recentError = $state('');
  let showingRecent = $state(false);
  // Recent foods greet an empty page; once foods are queued they move to
  // their own tab, reached by a button or (on mobile) a swipe.
  const recentTab = $derived(!replaceId && queued.length > 0);
  const onRecent = $derived(recentTab && showingRecent);
  const recentInline = $derived(
    !replaceId && !recentTab && !query.trim() && !selected && !scannedBarcode,
  );
  // Swipes may start on food rows, but not on controls with gestures of their own.
  const swipeIgnore =
    'input, textarea, select, a, details, [contenteditable], .queue-button, .queued-food';

  /** Queue a food at the amount its detail view would offer: its last use
   * near this time, else its latest, else its default serving. Recent foods
   * carry that offer; search results load it. */
  async function quickQueue(food: Food, offer?: Offer) {
    error = '';
    try {
      const chosen = offer ?? (await loadFoodDetail(food.id, { time }));
      enqueue(
        queuedFood(food, chosen.portions, offeredAmount(chosen), date, time),
      );
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not queue food';
      throw cause;
    }
  }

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
    if (!replaceId)
      loadRecentFoods(clockTime())
        .then((foods) => (recent = foods))
        .catch(() => (recentError = 'Could not load recent foods'));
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
    showingRecent = false;
    detailRequest.invalidate();
    scannedBarcode = '';
    selected = null;
    detail = null;
  }

  /** On mobile, a tapped food opens full screen ready to retype its amount.
   * iOS only raises a keyboard for focus within the tap itself, so a
   * decimal input takes focus now and hands it to the quantity on load. */
  function tap(food: Food) {
    focusQuantity = isMobileViewport();
    if (focusQuantity) keypadProxy.focus({ preventScroll: true });
    void choose(food);
  }

  async function choose(food: Food) {
    selected = food;
    detail = null;
    error = '';
    try {
      const found = await detailRequest.load(food.id, { time });
      if (found && selected?.id === food.id) {
        detail = found;
        const initial = offeredAmount(found);
        portionId = initial.id;
        quantity = initial.quantity;
      }
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not load food';
    }
  }

  function enqueue(item: Omit<QueuedFood, 'id'>) {
    diaryQueue.hydrate(sessionStorage);
    diaryQueue.add([item]);
  }

  let portion = $derived(
    detail?.portions.find((item) => item.id === portionId),
  );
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
      (queued.length > 0 ||
        (event.submitter as HTMLButtonElement | null)?.value === 'queue');
    busy = true;
    error = '';
    try {
      const amount = { id: portion.id, quantity };
      if (queue) {
        enqueue(queuedFood(selected, detail.portions, amount, date, time));
        selected = null;
        detail = null;
        query = '';
        results = null;
        scannedBarcode = '';
        // Straight back to searching for the next food.
        search.focus();
      } else {
        const draft = {
          food_id: selected.id,
          portion_id: amount.id,
          quantity,
          ...diaryTime(date, time),
        };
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
  <!-- Raises the decimal keypad within a food tap; see tap(). -->
  <input
    class="keypad-proxy"
    type="text"
    inputmode="decimal"
    tabindex="-1"
    aria-hidden="true"
    bind:this={keypadProxy}
  />
  <FoodSearch
    bind:this={search}
    bind:query
    bind:results
    {time}
    autofocus
    layout="page"
    header={searchHeader}
    children={afterResults}
    onSelect={tap}
    onQueue={replaceId ? undefined : (food) => quickQueue(food)}
    onInput={searchInput}
    showResults={!selected && !onRecent}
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
        recent={recentTab
          ? {
              showing: showingRecent,
              toggle: () => (showingRecent = !showingRecent),
            }
          : null}
      />
    </div>
  {/if}
{/snippet}

{#snippet recentList()}
  {#if recent}
    <RecentFoods
      foods={recent}
      disabled={busy || $diaryQueue.busy}
      onSelect={(food) => {
        showingRecent = false;
        tap(food);
      }}
      onQueue={(food) => quickQueue(food, food)}
    />
  {:else if recentError}<p class="error">{recentError}</p>
  {:else}<p>Loading recent foods…</p>{/if}
{/snippet}

{#snippet afterResults()}
  <div
    class="add-food-panel"
    use:swipe={{
      enabled: recentTab && !selected,
      ignore: swipeIgnore,
      navigate: (direction) => (showingRecent = direction === 1),
    }}
  >
    {#if onRecent}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {@render recentList()}
    {:else}
      {@render searchPanel()}
      {#if recentInline}{@render recentList()}{/if}
    {/if}
  </div>
{/snippet}

{#snippet searchPanel()}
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
    <FoodLogSheet
      food={selected}
      {detail}
      bind:portionId
      bind:quantity
      busy={busy || $diaryQueue.busy}
      replacing={!!replaceId}
      queueOnly={queued.length > 0}
      correctionHref={scannedBarcode
        ? withReplacement(
            `/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}&from=${encodeURIComponent(selected.id)}&name=${encodeURIComponent(selected.name)}&brand=${encodeURIComponent(selected.brand || '')}`,
            replaceId,
            time,
          )
        : null}
      {focusQuantity}
      onBack={() => {
        selected = null;
        detail = null;
      }}
      onsubmit={log}
    />
  {/if}
  {#if !replaceId && date}
    <DiaryQueue {date} standalone={false} />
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
  .add-food-panel {
    min-height: 50vh;
    touch-action: pan-y pinch-zoom;
  }
  .keypad-proxy {
    position: fixed;
    top: 0;
    left: 0;
    width: 1px;
    height: 1px;
    padding: 0;
    border: 0;
    opacity: 0;
    pointer-events: none;
  }
</style>
