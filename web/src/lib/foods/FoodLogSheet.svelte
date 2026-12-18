<script lang="ts">
  import { forPortion, recipeMacroDisplay } from './nutrition';
  import { selectedFoodMass, type FoodDetail } from './food-detail';
  import type { Food } from './food-search';
  import LastUsed from './LastUsed.svelte';
  import PortionPicker from './PortionPicker.svelte';
  import { fitVisualViewport } from '../ui/viewport';

  let {
    food,
    detail,
    portionId = $bindable(),
    quantity = $bindable(),
    busy = false,
    replacing = false,
    queueOnly = false,
    correctionHref = null,
    focusQuantity = false,
    onBack,
    onsubmit,
  }: {
    food: Food;
    /** Null while the food's portions and nutrients load. */
    detail: FoodDetail | null;
    portionId: string;
    quantity: number;
    busy?: boolean;
    replacing?: boolean;
    /** Once foods are queued, more foods join the queue rather than the diary. */
    queueOnly?: boolean;
    /** Offered after a barcode match, to correct its nutrition or serving. */
    correctionHref?: string | null;
    focusQuantity?: boolean;
    onBack: () => void;
    onsubmit: (event: SubmitEvent) => void;
  } = $props();

  const portion = $derived(detail?.portions.find((p) => p.id === portionId));
  const mass = $derived(
    selectedFoodMass(detail?.portions ?? [], portionId, quantity, {
      flow: 'manual',
    }),
  );
  const sourceLabel = $derived(
    food.source === 'custom'
      ? 'your custom food'
      : food.source === 'off'
        ? 'Open Food Facts'
        : food.source.toUpperCase(),
  );
  function display(value: number | undefined) {
    return value === undefined ? '—' : Number(value.toFixed(1)).toString();
  }
</script>

<!-- Mobile: a full-screen view with the amount and log/queue actions
     pinned at the bottom. Desktop: inline below the search box. -->
<section class="food-sheet" aria-label={food.name} use:fitVisualViewport>
  <header class="sheet-top">
    <button type="button" class="quiet" onclick={onBack}>← Results</button>
    <h2>{food.name}</h2>
  </header>
  <div class="sheet-body">
    <LastUsed foodId={food.id} />
    {#if correctionHref}
      <p>
        Not the right nutrition or serving size? <a href={correctionHref}
          >Create a corrected food for this barcode</a
        >. It will be offered first next time you scan.
      </p>
    {/if}
    {#if detail}
      <h3>Nutrition preview</h3>
      <p>Values from {sourceLabel}. Confirm the label before logging.</p>
      <table class="nutrition">
        <thead
          ><tr
            ><th>Nutrient</th><th>Per 100 g</th><th>For {display(mass)} g</th
            ></tr
          ></thead
        >
        <tbody
          >{#each recipeMacroDisplay as macro}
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
    {:else}<p>Loading food…</p>{/if}
  </div>
  {#if detail}
    <form class="sheet-controls" {onsubmit}>
      <PortionPicker
        portions={detail.portions}
        bind:portionId
        bind:quantity
        {focusQuantity}
      />
      <div class="logging-actions">
        {#if replacing || !queueOnly}<button
            class="action"
            type="submit"
            value="log"
            disabled={busy || !portion}
            >{replacing ? 'Replace food' : 'Log'}</button
          >{/if}
        {#if !replacing}<button
            class="action queue-action"
            type="submit"
            value="queue"
            disabled={busy || !portion}>Queue</button
          >{/if}
      </div>
    </form>
  {/if}
</section>

<style>
  .food-sheet {
    display: flex;
    flex-direction: column;
  }
  /* Desktop keeps the amount above the nutrition preview. */
  .sheet-top {
    order: -2;
  }
  .sheet-controls {
    order: -1;
    margin: 1rem 0;
    padding: 1.25rem;
    border: 1px solid var(--hairline);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow-sm);
  }
  .logging-actions {
    display: flex;
    gap: 0.75rem;
  }
  .logging-actions .action {
    flex: 1;
    min-width: 0;
    width: auto;
  }
  .queue-action {
    background: var(--surface);
    border-color: var(--hairline-strong);
    color: var(--ink);
    box-shadow: var(--shadow-sm);
  }
  .queue-action:hover:not(:disabled) {
    background: var(--surface-2);
  }
  /* The only way forward once foods are queued. */
  .queue-action:only-child {
    background: var(--accent);
    border-color: transparent;
    color: var(--on-accent);
  }
  .queue-action:only-child:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  @media (max-width: 899.98px) {
    .food-sheet {
      position: fixed;
      z-index: 30;
      left: 0;
      right: 0;
      top: var(--viewport-top, 0);
      height: var(--viewport-height, 100dvh);
      background: var(--bg);
    }
    .sheet-top,
    .sheet-controls {
      order: 0;
    }
    .sheet-top {
      padding: calc(env(safe-area-inset-top, 0px) + 0.5rem) 1rem 0.5rem;
      border-bottom: 1px solid var(--hairline);
    }
    .sheet-top h2 {
      margin: 0.25rem 0 0;
    }
    .sheet-body {
      flex: 1;
      min-height: 0;
      overflow-y: auto;
      overscroll-behavior: contain;
      padding: 0 1rem 1rem;
    }
    .sheet-controls {
      margin: 0;
      padding: 0.75rem 1rem calc(var(--safe-bottom) + 0.75rem);
      border: 0;
      border-top: 1px solid var(--hairline);
      border-radius: var(--radius-lg) var(--radius-lg) 0 0;
      background: var(--surface);
      box-shadow: 0 -8px 24px -12px rgb(0 0 0 / 0.18);
    }
    .sheet-controls :global(.portion-picker) {
      margin-bottom: 0.5rem;
    }
    /* One scrolling row of servings keeps the controls compact. */
    .sheet-controls :global(.portion-pills) {
      display: flex;
      flex-wrap: nowrap;
      max-width: 100%;
      overflow-x: auto;
    }
    .sheet-controls :global(.portion-pills label) {
      flex: none;
      white-space: nowrap;
    }
    .sheet-controls :global(input) {
      margin: 0.25rem 0 0.75rem;
    }
  }
</style>
