<script lang="ts">
  import { onMount } from 'svelte';
  import { diaryQueue, logQueuedFoods } from './diary-queue';
  import { holdToSelect } from './hold-to-select';
  import { queueMacros } from './queue-macros';
  import { swipeDeleteIds, swipeDeleteRows } from './swipe-delete';
  import { mobileViewport } from '../ui/viewport';
  import { Trash2 } from '@lucide/svelte';
  import { loadFoodDetail } from '../foods/food-detail';
  import type { NutrientPer100g } from '../foods/nutrition';
  import MacroSummary from '../progress/MacroSummary.svelte';
  import { amountLabel } from '../foods/portions';
  import PortionPicker from '../foods/PortionPicker.svelte';
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';

  let {
    date,
    onLogged,
    standalone = true,
  }: {
    date: string;
    onLogged?: (complete: boolean) => void | Promise<void>;
    /** Show its own date heading and log/add actions; false when the page
     * already supplies the date, time and logging controls. */
    standalone?: boolean;
  } = $props();
  let expanded = $state<string[]>([]);
  let error = $state('');
  const items = $derived(
    $diaryQueue.items.filter((item) => item.local_date === date),
  );
  // Per-100 g nutrition of each queued food, loaded once per food for the
  // queue's macro summary.
  let per100g = $state<Record<string, NutrientPer100g[]>>({});
  const loading = new Set<string>();
  $effect(() => {
    for (const id of new Set(items.map((item) => item.food_id))) {
      if (per100g[id] || loading.has(id)) continue;
      loading.add(id);
      loadFoodDetail(id)
        .then((detail) => (per100g = { ...per100g, [id]: detail.nutrients }))
        .catch(() => (error = 'Could not load nutrition for queued foods'))
        .finally(() => loading.delete(id));
    }
  });
  const macros = $derived(queueMacros(items, per100g));
  // Selection for removing several foods at once: checkboxes on desktop;
  // on touch, hold a food to start, then tap others, as in the diary.
  let selected = $state<string[]>([]);
  const chosen = $derived(
    selected.filter((id) => items.some((item) => item.id === id)),
  );
  const allChosen = $derived(
    items.length > 0 && chosen.length === items.length,
  );
  function toggle(id: string, adding = !chosen.includes(id)) {
    selected = adding
      ? [...new Set([...chosen, id])]
      : chosen.filter((other) => other !== id);
  }
  function toggleAll() {
    selected = allChosen ? [] : items.map((item) => item.id);
  }
  /** In selection mode, a tap on a food (not its controls) toggles it. */
  function tapFood(event: MouseEvent, id: string) {
    if (
      !chosen.length ||
      (event.target as HTMLElement).closest(
        'input, button, a, label, .portion-picker',
      )
    )
      return;
    toggle(id);
  }
  /** Indeterminate is a property only, never an attribute. */
  function mixed(node: HTMLInputElement, value: boolean) {
    node.indeterminate = value;
    return { update: (next: boolean) => (node.indeterminate = next) };
  }
  onMount(() => {
    try {
      diaryQueue.hydrate(sessionStorage);
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Could not restore the food queue';
    }
  });
  function update(id: string, portionId: string, quantity: number) {
    try {
      diaryQueue.update(id, portionId, quantity);
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not save the queue';
    }
  }
  function remove(...ids: string[]) {
    try {
      diaryQueue.remove(...ids);
      selected = chosen.filter((id) => !ids.includes(id));
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not save the queue';
    }
  }
  // Touch only, on the mobile layout, as in the diary: swiping a food left
  // removes it, or the whole selection it belongs to. Its open editor keeps
  // its own gestures.
  let mobileLayout = $state(false);
  onMount(() => {
    const viewport = matchMedia(mobileViewport);
    const updateLayout = () => (mobileLayout = viewport.matches);
    updateLayout();
    viewport.addEventListener('change', updateLayout);
    return () => viewport.removeEventListener('change', updateLayout);
  });
  let list = $state<HTMLElement>();
  const swipeDelete = swipeDeleteRows();
  /** Rows that slide with a swiped food: the rest of its selection. */
  const swipeGroup = (id: string) => () => {
    const ids = swipeDeleteIds(id, chosen);
    const rows = list?.querySelectorAll<HTMLElement>('[data-queue-id]');
    return [...(rows ?? [])].filter(
      ({ dataset: { queueId } }) =>
        queueId !== id && ids.includes(queueId ?? ''),
    );
  };
  const swipeLabel = (id: string) => {
    const count = swipeDeleteIds(id, chosen).length;
    return count > 1 ? `Remove ${count}` : 'Remove';
  };
  async function log(event: SubmitEvent) {
    event.preventDefault();
    error = '';
    try {
      await logQueuedFoods(date);
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not log queued foods';
    }
    // Refresh the diary even if only part of the queue succeeded.
    await onLogged?.(!error);
  }
</script>

{#if items.length || error}
  <section class="card" aria-label="Queued foods">
    {#if standalone}<h2>Queue for {date} · {items.length}</h2>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if items.length}
      <div class="queue-macros" role="group" aria-label="Queued food totals">
        <MacroSummary values={macros} />
      </div>
    {/if}
    <fieldset disabled={$diaryQueue.busy} bind:this={list}>
      {#if items.length}
        <div class="queue-selection">
          <label
            ><input
              type="checkbox"
              checked={allChosen}
              use:mixed={chosen.length > 0 && !allChosen}
              onchange={toggleAll}
            /> Select all</label
          >
          {#if chosen.length}
            <button
              type="button"
              class="remove-chosen"
              onclick={() => remove(...chosen)}
              >Remove {chosen.length} selected</button
            >
          {/if}
        </div>
      {/if}
      {#each items as item (item.id)}
        {@const portion = item.portions.find((p) => p.id === item.portion_id)}
        <!-- Touch selection starts with a hold; keyboard users have the checkbox. -->
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <section
          class="queued-food swipe-row"
          class:selected={chosen.includes(item.id)}
          aria-label={item.name}
          data-queue-id={item.id}
          use:holdToSelect={() => toggle(item.id, true)}
          use:swipeDelete={{
            enabled:
              mobileLayout && !$diaryQueue.busy && !expanded.includes(item.id),
            group: swipeGroup(item.id),
            remove: () => remove(...swipeDeleteIds(item.id, chosen)),
          }}
          onclick={(event) => tapFood(event, item.id)}
        >
          <!-- Touch-only: revealed by swiping; keyboard users have Remove. -->
          <button
            type="button"
            class="swipe-delete"
            data-swipe-confirm
            tabindex="-1"
            aria-hidden="true"
            ><Trash2 size={18} aria-hidden="true" />{swipeLabel(
              item.id,
            )}</button
          >
          <label class="item-selection"
            ><input
              type="checkbox"
              checked={chosen.includes(item.id)}
              onchange={() => toggle(item.id)}
              aria-label={`Select ${item.name}`}
            /></label
          >
          <div class="queued-food-body">
            <strong>{item.name}</strong>
            {#if item.brand}<small>{item.brand}</small>{/if}
            <p>
              {amountLabel(portion, item.quantity)} · {new Date(
                item.eaten_at,
              ).toLocaleTimeString([], {
                hour: 'numeric',
                minute: '2-digit',
                timeZone: item.time_zone,
              })}
            </p>
            <div class="queue-actions">
              <EditDeleteAction
                kind="edit"
                label={expanded.includes(item.id) ? 'Hide' : 'Edit'}
                ariaLabel={`${expanded.includes(item.id) ? 'Hide' : 'Edit'} amount / serving of ${item.name}`}
                expanded={expanded.includes(item.id)}
                controls={`queue-edit-${item.id}`}
                onclick={() =>
                  (expanded = expanded.includes(item.id)
                    ? expanded.filter((id) => id !== item.id)
                    : [...expanded, item.id])}
              />
              <EditDeleteAction
                kind="delete"
                ariaLabel={`Remove ${item.name} from queue`}
                onclick={() => remove(item.id)}
              />
            </div>
            {#if expanded.includes(item.id)}
              <div id={`queue-edit-${item.id}`}>
                <div
                  class="item-macros"
                  role="group"
                  aria-label={`${item.name} macros`}
                >
                  <MacroSummary values={queueMacros([item], per100g)} />
                </div>
                <PortionPicker
                  portions={item.portions}
                  portionId={item.portion_id}
                  quantity={item.quantity}
                  group={`queue-${item.id}`}
                  onChange={(portionId, quantity) =>
                    update(item.id, portionId, quantity)}
                />
              </div>
            {/if}
          </div>
        </section>
      {/each}
      {#if standalone}
        <form class="queue-actions" onsubmit={log}>
          <button class="action" type="submit" disabled={!items.length}
            >{$diaryQueue.busy ? 'Logging…' : 'Log queued foods'}</button
          >
          <a href={`/foods?date=${encodeURIComponent(date)}`}>Add more food</a>
          <a href={`/scan?date=${encodeURIComponent(date)}`}>Scan barcode</a>
        </form>
      {/if}
    </fieldset>
  </section>
{/if}

<style>
  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    min-width: 0;
  }
  .queue-macros,
  .item-macros {
    padding-bottom: 0.5rem;
  }
  .queue-selection {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding-bottom: 0.5rem;
    border-bottom: 1px solid var(--hairline);
  }
  .queue-selection label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 2.75rem;
  }
  .remove-chosen {
    border: 1px solid var(--danger);
    border-radius: var(--radius-pill);
    padding: 0.5rem 0.9rem;
    background: var(--danger-soft);
    color: var(--error);
    font-size: 0.85rem;
  }
  .queued-food {
    display: flex;
    gap: 0.75rem;
    border-bottom: 1px solid var(--hairline);
    padding: 0.75rem 0;
  }
  .queued-food.selected {
    background: var(--accent-soft);
    box-shadow: inset 3px 0 0 var(--accent);
  }
  .queued-food-body {
    flex: 1;
    min-width: 0;
  }
  .item-selection {
    display: flex;
    align-items: flex-start;
    padding-top: 0.15rem;
  }
  /* Touch selects by holding a food, as in the diary. */
  @media (max-width: 899.98px) {
    .item-selection {
      display: none;
    }
    .queued-food {
      padding-left: 0.5rem;
    }
  }
  small {
    display: block;
  }
  .queue-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    margin: 0.5rem 0;
  }
</style>
