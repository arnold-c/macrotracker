<script lang="ts">
  import type { Snippet } from 'svelte';
  import LibraryFoodView from './LibraryFoodView.svelte';
  import MacroSummary from '$lib/progress/MacroSummary.svelte';
  import { libraryUsageLabel, type LibraryFood } from './library';

  let {
    food,
    expanded,
    ontoggle,
    leading,
    details,
    actions,
  }: {
    food: LibraryFood;
    expanded: boolean;
    ontoggle: () => void;
    /** Rendered before the name, e.g. a selection checkbox. */
    leading?: Snippet;
    /** Extra metadata rendered after the brand. */
    details?: Snippet;
    /** Trailing grid cells; each top-level element becomes a column. */
    actions?: Snippet;
  } = $props();
</script>

<li class="card">
  <div class="library-item-header">
    <div class="library-item-title">
      {@render leading?.()}
      <div class="library-name-and-summary">
        <button
          type="button"
          class="library-view-toggle"
          aria-expanded={expanded}
          aria-controls={`library-view-${food.id}`}
          onclick={ontoggle}>{food.name}</button
        >
        <div
          class="library-serving"
          aria-label={`${food.serving.label}, ${Number(food.serving.grams.toFixed(1))} g`}
        >
          <small
            >{food.serving.label} · {Number(food.serving.grams.toFixed(1))} g</small
          >
          <MacroSummary values={food.serving.nutrients} />
        </div>
      </div>
      {food.brand || ''}
      {@render details?.()}
      <small class="library-usage">{libraryUsageLabel(food)}</small>
      {#if food.hidden_from_search}<small class="library-usage"
          >Ignored in future searches</small
        >{/if}
    </div>
    {@render actions?.()}
  </div>
  <div id={`library-view-${food.id}`} hidden={!expanded}>
    {#if expanded}<LibraryFoodView {food} />{/if}
  </div>
</li>

<style>
  .library-usage {
    display: block;
    color: var(--ink-soft);
    margin-top: 0.25rem;
  }
  .library-item-header {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-auto-flow: column;
    grid-auto-columns: auto;
    align-items: center;
    gap: 0.75rem;
  }
  .library-item-title {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .library-name-and-summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1.25rem;
  }
  .library-serving {
    min-width: 0;
  }
  .library-serving small {
    display: block;
    color: var(--ink-soft);
    font-size: 0.75rem;
  }
  .library-view-toggle {
    padding: 0.25rem 0;
    margin: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    text-align: left;
    font: inherit;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .library-view-toggle:hover {
    text-decoration: underline;
    background: transparent;
  }
  .library-view-toggle:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 3px;
  }
</style>
