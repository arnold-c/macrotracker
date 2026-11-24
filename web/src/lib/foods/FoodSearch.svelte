<script lang="ts">
  import { CircleX, X } from '@lucide/svelte';
  import { json } from '$lib/api';
  import { onDestroy, onMount, type Snippet } from 'svelte';
  import {
    sources,
    sourceLabels,
    readSources,
    saveSources,
    moveSource,
    readFolded,
    saveFolded,
    withFolded,
    type Source,
  } from './source-preferences';
  import { api } from '../api';
  import { loadFoodDetail } from './food-detail';
  import { mainMacroDisplay, type NutrientPer100g } from './nutrition';
  import {
    searchGroupFoods,
    type Food,
    type Results,
    type SearchTools,
  } from './food-search';
  import { liveResults, type SearchPart } from './live-search';
  import LastUsed from './LastUsed.svelte';
  import QueueButton from './QueueButton.svelte';
  import { foodTimeQuery } from './food-time';
  import AiTrace from '../ai/AiTrace.svelte';
  import { classifierLabel, type ClassifierReport } from '../ai/ai-diagnostics';

  let {
    query = $bindable(''),
    results = $bindable<Results | null>(null),
    onSelect,
    onQueue,
    onInput = () => {},
    showResults = true,
    barcode = false,
    time = '',
    label = 'Search foods',
    autofocus = false,
    layout = 'inline',
    header,
    children,
  }: {
    query: string;
    results: Results | null;
    onSelect: (food: Food) => void;
    /** Adds a + to each result that queues it without opening it. */
    onQueue?: (food: Food) => void | Promise<void>;
    onInput?: () => void;
    showResults?: boolean;
    barcode?: boolean;
    time?: string;
    label?: string;
    /** Place the cursor here on arrival; SvelteKit focuses `autofocus`
     * elements after client-side navigation too. */
    autofocus?: boolean;
    /** `page` pins `header` and the search box to the top of the viewport,
     * renders `children` after the results and moves search settings below. */
    layout?: 'inline' | 'page';
    header?: Snippet<[SearchTools]>;
    children?: Snippet;
  } = $props();

  let error = $state('');
  let request = 0;
  // Each keystroke searches personal foods and the catalogue at once,
  // aborting the previous keystroke's requests.
  let personal = $state<SearchPart | null>(null);
  let catalogue = $state<SearchPart | null>(null);
  let pending: AbortController | undefined;
  // Text whose catalogue search is still running, if any.
  let searchingFor = $state<string | null>(null);
  const searching = $derived(
    searchingFor !== null && searchingFor === query.trim(),
  );
  let order = $state<Source[]>([...sources]);
  // Result sections the user has folded, remembered across visits.
  let folded = $state<string[]>([]);
  function fold(group: string, isFolded: boolean) {
    const next = withFolded(folded, group, isFolded);
    if (next === folded) return;
    folded = next;
    saveFolded(folded);
  }
  let enabled = $state<Source[]>([...sources]);
  let favorites = $state<string[]>([]);
  let hidden = $state<string[]>([]);
  let updatingHidden = $state(false);
  const used = $derived(
    Object.entries(results?.usage ?? {})
      .filter(([, [count]]) => count > 0)
      .map(([id]) => id),
  );
  let showMacros = $state(true);
  let classifierEnabled = $state(false);
  let classifying = $state(false);
  let recommendation = $state<string | null>(null);
  let classifierMessage = $state('');
  let classifierReport = $state<ClassifierReport | null>(null);
  const canClassify = $derived(
    classifierEnabled &&
      !barcode &&
      !!results &&
      [...results.custom, ...results.common, ...results.branded].length > 0,
  );
  const tools = $derived<SearchTools>({
    classify: canClassify ? classify : null,
    classifying,
  });
  let nutrition = $state<
    Record<string, { key: string; amount_per_100g: number }[]>
  >({});
  const macroKeys = mainMacroDisplay;
  const pendingNutrition = new Set<string>();
  async function loadMacros(food: Food) {
    if (nutrition[food.id] || pendingNutrition.has(food.id)) return;
    pendingNutrition.add(food.id);
    try {
      const detail = await loadFoodDetail(food.id);
      nutrition = { ...nutrition, [food.id]: detail.nutrients };
    } catch {
      error = 'Could not load nutrition for some foods';
    } finally {
      pendingNutrition.delete(food.id);
    }
  }
  /** Searches include each result's macros; only results supplied without
   * them (barcode matches) need a detail request per food. */
  function macrosOf(food: Food): NutrientPer100g[] | undefined {
    return results?.macros
      ? (results.macros[food.id] ?? [])
      : nutrition[food.id];
  }
  $effect(() => {
    if (showMacros && showResults && results && !results.macros) {
      for (const food of [
        ...results.custom,
        ...results.common,
        ...results.branded,
      ])
        void loadMacros(food);
    }
  });
  onMount(() => {
    const preference = readSources();
    order = preference.order;
    folded = readFolded();
    enabled = preference.enabled;
    api<{ routing: { tasks: Record<string, unknown> } }>('/ai/keys')
      .then(
        (status) =>
          (classifierEnabled = !!status.routing.tasks.food_classifier),
      )
      .catch(() => {});
    api<string[]>('/foods/search/hidden')
      .then((ids) => (hidden = ids))
      .catch(() => {
        error = 'Could not load hidden suggestions';
      });
    api<string[]>('/favorites')
      .then((ids) => (favorites = ids))
      .catch(() => {
        error = 'Could not load favourites';
      });
  });
  async function toggleFavorite(food: Food) {
    const isFavorite = favorites.includes(food.id);
    try {
      await api<void>(`/favorites/${encodeURIComponent(food.id)}`, {
        method: isFavorite ? 'DELETE' : 'PUT',
      });
      favorites = isFavorite
        ? favorites.filter((id) => id !== food.id)
        : [...favorites, food.id];
      if (query.trim()) search();
    } catch {
      error = 'Could not update favourite';
    }
  }
  async function updateHidden(food?: Food) {
    if (updatingHidden) return;
    updatingHidden = true;
    try {
      await api<void>(
        food
          ? `/foods/search/hidden/${encodeURIComponent(food.id)}`
          : '/foods/search/hidden',
        { method: food ? 'PUT' : 'DELETE' },
      );
      hidden = food ? [...new Set([...hidden, food.id])] : [];
      // Hiding updates the existing groups in place; only restoration needs
      // a new search to retrieve foods excluded by the server.
      if (!food && query.trim()) search();
    } catch {
      error = food ? 'Could not hide suggestion' : 'Could not restore suggestions';
    } finally {
      updatingHidden = false;
    }
  }
  function toggle(source: Source) {
    enabled = enabled.includes(source)
      ? enabled.filter((s) => s !== source)
      : [...enabled, source];
    saveSources(order, enabled);
    search();
  }
  function move(source: Source, direction: -1 | 1) {
    order = moveSource(order, source, direction);
    saveSources(order, enabled);
  }
  let searchField: HTMLInputElement | undefined;
  const searchId = $props.id();
  /** Return the cursor to the search box, e.g. after queuing a food. */
  export function focus() {
    searchField?.focus();
  }
  // After a result is queued with +, the next tap on the box selects its
  // text so typing replaces it with the next food.
  let selectOnTap = false;
  async function queueResult(food: Food) {
    await onQueue?.(food);
    selectOnTap = true;
  }
  function tapSearch() {
    if (!selectOnTap) return;
    selectOnTap = false;
    // Deferred so the tap's own caret placement (notably iOS) doesn't undo it.
    setTimeout(() => searchField?.setSelectionRange(0, query.length));
  }
  function typed() {
    selectOnTap = false;
    search();
  }
  /** Our own clear button, so phones get the one desktop browsers draw. */
  function clearSearch() {
    query = '';
    selectOnTap = false;
    search();
    searchField?.focus();
  }
  onDestroy(() => {
    pending?.abort();
    request++;
  });

  async function classify() {
    if (!results || classifying) return;
    const current = request;
    const ids = [...results.custom, ...results.common, ...results.branded]
      .filter(
        (food) =>
          enabled.includes(food.source as Source) && !hidden.includes(food.id),
      )
      .map((food) => food.id);
    classifying = true;
    classifierMessage = '';
    recommendation = null;
    classifierReport = null;
    try {
      const decision = await api<ClassifierReport>('/foods/classify', {
        method: 'POST',
        ...json({ query: query.trim(), ids }),
      });
      if (current === request) {
        recommendation = decision.food_id;
        classifierReport = decision;
        classifierMessage = classifierLabel(decision);
      }
    } catch {
      if (current === request)
        classifierMessage =
          'AI recommendation unavailable. You can still choose any result.';
    } finally {
      classifying = false;
    }
  }

  /** Narrow what is shown to the new text at once, then replace it as the
   * personal (milliseconds) and catalogue searches answer. */
  function search() {
    pending?.abort();
    recommendation = null;
    classifierMessage = '';
    classifierReport = null;
    request++;
    error = '';
    onInput();
    const text = query.trim();
    if (!text || (!barcode && !enabled.length)) {
      personal = null;
      catalogue = null;
      searchingFor = null;
      results = null;
      return;
    }
    const { signal } = (pending = new AbortController());
    searchingFor = text;
    results = liveResults(text, personal, catalogue);
    void load('personal', text, signal);
    void load('catalogue', text, signal);
  }

  async function load(
    scope: 'personal' | 'catalogue',
    text: string,
    signal: AbortSignal,
  ) {
    try {
      const found = await api<Results>(
        `/foods/search/${scope}?complete_macros=true&q=${encodeURIComponent(text)}&sources=${encodeURIComponent(enabled.join(','))}&${foodTimeQuery(time)}`,
        { signal },
      );
      // A parent may also reset the text without a new search.
      if (signal.aborted || text !== query.trim()) return;
      if (scope === 'personal') personal = { text, results: found };
      else {
        catalogue = { text, results: found };
        searchingFor = null;
      }
      results = liveResults(text, personal, catalogue);
    } catch {
      if (signal.aborted) return;
      error = 'Search failed';
      if (scope === 'catalogue') searchingFor = null;
    }
  }
</script>

{#snippet sourceSettings()}
  {#if !barcode}
    <details>
      <summary>Food sources</summary>
      <ul class="source-order">
        {#each order as source, index (source)}
          <li>
            <label
              ><input
                type="checkbox"
                checked={enabled.includes(source)}
                onchange={() => toggle(source)}
              />
              {sourceLabels[source]}</label
            >
            <button
              type="button"
              aria-label={`Move ${sourceLabels[source]} up`}
              disabled={index === 0}
              onclick={() => move(source, -1)}>↑</button
            >
            <button
              type="button"
              aria-label={`Move ${sourceLabels[source]} down`}
              disabled={index === order.length - 1}
              onclick={() => move(source, 1)}>↓</button
            >
          </li>
        {/each}
      </ul>
    </details>
    {#if hidden.length}
      <button
        type="button"
        class="quiet"
        disabled={updatingHidden}
        onclick={() => updateHidden()}
        >Restore hidden suggestions ({hidden.length})</button
      >
    {/if}
  {/if}
{/snippet}

{#snippet macroToggle()}
  <label
    ><input type="checkbox" bind:checked={showMacros} /> Show macros per 100 g</label
  >
{/snippet}

{#snippet searchBox()}
  <label for={searchId}>{label}</label>
  <div class="search-input">
    <!-- svelte-ignore a11y_autofocus -->
    <input
      {autofocus}
      id={searchId}
      bind:this={searchField}
      type="search"
      placeholder="Banana, eggs, protein bar…"
      bind:value={query}
      oninput={typed}
      onclick={tapSearch}
    />
    {#if query}
      <button
        type="button"
        class="clear-search"
        aria-label="Clear search"
        title="Clear search"
        onpointerdown={(event) => event.preventDefault()}
        onclick={clearSearch}><X size={18} aria-hidden="true" /></button
      >
    {/if}
  </div>
{/snippet}

{#if layout === 'page'}
  <div class="search-bar">
    {@render header?.(tools)}
    {@render searchBox()}
  </div>
{:else}
  {@render searchBox()}
  {@render sourceSettings()}
{/if}
{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if showResults && searching}<p role="status">Searching food databases…</p>{/if}
{#if showResults && results}
  {#if layout === 'inline'}{@render macroToggle()}{/if}
  {#if layout === 'inline' && canClassify}
    <button type="button" disabled={classifying} onclick={classify}
      >{classifying
        ? 'Finding best match…'
        : 'Suggest best match with AI'}</button
    >
  {/if}
  {#if classifierMessage}<p role="status">{classifierMessage}</p>{/if}
  {#if classifierReport?.trace}<AiTrace
      trace={classifierReport.trace}
      label="Food decision"
    />{/if}
  {#each barcode ? ['barcode'] : ['used', ...(recommendation ? ['recommended'] : []), 'favorites', ...order] as group}
    {@const foods = barcode
      ? [...results.custom, ...results.common, ...results.branded]
      : searchGroupFoods(results, group, enabled, used, favorites, recommendation, hidden)}
    {#if foods.length}
      <details
        class="search-group"
        open={!folded.includes(group)}
        ontoggle={(event) => fold(group, !event.currentTarget.open)}
      >
        <summary
          ><h2>
            {barcode
              ? 'Barcode matches'
              : group === 'used'
                ? 'Previously logged'
              : group === 'recommended'
                ? 'AI recommended'
                : group === 'favorites'
                  ? 'Favourites'
                  : sourceLabels[group as Source]}
            <small>({foods.length})</small>
          </h2></summary
        >
        <ul>
          {#each foods as food (food.id)}
            <li class="card food-search-row">
              <button
                type="button"
                class="food-result"
                onclick={() => onSelect(food)}
              >
                <strong>{food.name}</strong><small
                  >{food.brand || food.source}</small
                >
                <LastUsed foodId={food.id} />
                {#if showMacros}
                  {@const macros = macrosOf(food)}
                  {#if macros}
                    <small
                      >{macroKeys
                        .map((macro) => {
                          const value = macros.find(
                            (item) => item.key === macro.key,
                          )?.amount_per_100g;
                          return `${macro.label}: ${value === undefined ? '—' : Number(value.toFixed(1))} ${macro.unit}`;
                        })
                        .join(' · ')}</small
                    >
                  {:else}<small>Loading nutrition…</small>{/if}
                {/if}
              </button>
              <div class="food-search-actions">
                {#if onQueue}
                  <QueueButton
                    name={food.name}
                    onQueue={() => queueResult(food)}
                  />
                {/if}
                <button
                  type="button"
                  class="quiet"
                  aria-label={`${favorites.includes(food.id) ? 'Remove' : 'Add'} ${food.name} ${favorites.includes(food.id) ? 'from' : 'to'} favourites`}
                  aria-pressed={favorites.includes(food.id)}
                  onclick={() => toggleFavorite(food)}
                  >{favorites.includes(food.id) ? '★' : '☆'}</button
                >
                {#if !barcode}
                  <button
                    type="button"
                    class="quiet"
                    disabled={updatingHidden}
                    aria-label={`Hide ${food.name} from search suggestions`}
                    title="Hide from search suggestions"
                    onclick={() => updateHidden(food)}
                    ><CircleX size={22} aria-hidden="true" /></button
                  >
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      </details>
    {/if}
  {/each}
  {#if !searching && ![...results.custom, ...results.common, ...results.branded].some((food) => barcode || (enabled.includes(food.source as Source) && !hidden.includes(food.id)))}
    <p>
      {barcode
        ? 'No barcode match. Try a name search or create a custom food.'
        : 'No matches. Try a different name.'}
    </p>
  {/if}
{/if}
{#if layout === 'page'}
  {@render children?.()}
  <section class="search-settings" aria-label="Search settings">
    {@render macroToggle()}
    {@render sourceSettings()}
  </section>
{/if}

<style>
  /* Keep the search box reachable while scrolling results. */
  .search-bar {
    position: sticky;
    top: 0;
    z-index: 5;
    margin: 0 -0.5rem 1rem;
    padding: 0.5rem 0.5rem 0.25rem;
    background: var(--paper);
    box-shadow: 0 0.75rem 0.75rem -0.5rem var(--paper);
  }
  .search-bar .search-input {
    margin-bottom: 0;
  }
  /* The input sits beside its label rather than inside it, so mirror the
     label's size it used to inherit. */
  .search-input {
    position: relative;
    margin: 0.4rem 0 1rem;
    font-size: 0.85rem;
  }
  .search-input input {
    margin: 0;
    padding-right: 2.75rem;
  }
  /* Every browser gets the same clear button: hide WebKit's own. */
  .search-input input::-webkit-search-cancel-button {
    -webkit-appearance: none;
    appearance: none;
    display: none;
  }
  .clear-search {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: 2.75rem;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    background: none;
    color: var(--ink-soft);
    cursor: pointer;
  }
  .clear-search:hover,
  .clear-search:focus-visible {
    color: var(--ink);
  }
  .search-settings {
    display: grid;
    justify-items: start;
    gap: 0.5rem;
    margin-top: 2rem;
    padding-top: 1rem;
    border-top: 1px solid var(--hairline);
  }
  /* Desktop: + beside the favourite/hide pair. Mobile: + above them,
     leaving the result's macros more width. */
  .food-search-actions {
    display: grid;
    grid-template-rows: auto auto;
    grid-auto-flow: column;
    align-items: center;
    justify-items: center;
    column-gap: 0.5rem;
  }
  .food-search-actions :global(.queue-button) {
    grid-row: span 2;
  }
  @media (max-width: 899.98px) {
    .food-search-actions {
      grid-template-rows: none;
      grid-auto-flow: row;
      row-gap: 0.25rem;
    }
    .food-search-actions :global(.queue-button) {
      grid-row: auto;
    }
  }
  .food-search-actions button {
    min-width: 2.75rem;
    min-height: 2.75rem;
    display: grid;
    place-items: center;
  }
  .search-group summary {
    cursor: pointer;
  }
  .search-group summary h2 {
    display: inline;
  }
  .source-order li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin: 0.25rem 0;
  }
  .source-order label {
    flex: 1;
  }
  .source-order button {
    min-width: 2.75rem;
    min-height: 2.75rem;
  }
</style>
