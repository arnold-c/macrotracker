<script lang="ts">
  import { amountLabel } from './portions';
  import QueueButton from './QueueButton.svelte';
  import {
    offeredAmount,
    recentGroups,
    servingMacros,
    servingSize,
    type RecentFood,
  } from './recent-foods';
  import MacroSummary from '../progress/MacroSummary.svelte';

  let {
    foods,
    disabled = false,
    onSelect,
    onQueue,
  }: {
    foods: RecentFood[];
    disabled?: boolean;
    onSelect: (food: RecentFood) => void;
    onQueue: (food: RecentFood) => void;
  } = $props();
</script>

{#each recentGroups(foods) as group (group.label)}
  <section class="recent-group" aria-label={group.label}>
    <h2>{group.label}</h2>
    <ul>
      {#each group.foods as food (food.id)}
        {@const amount = offeredAmount(food)}
        {@const label = amountLabel(
          food.portions.find((portion) => portion.id === amount.id),
          amount.quantity,
        )}
        <li class="card food-search-row">
          <button
            type="button"
            class="food-result"
            onclick={() => onSelect(food)}
          >
            <strong>{food.name}</strong>
            {#if food.brand}<small>{food.brand}</small>{/if}
            <small>{servingSize(food)}</small>
            <MacroSummary values={servingMacros(food)} />
          </button>
          <QueueButton
            name={food.name}
            amount={label}
            {disabled}
            onQueue={() => onQueue(food)}
          />
        </li>
      {/each}
    </ul>
  </section>
{:else}
  <p class="recent-empty">No foods logged in the last few days.</p>
{/each}
