<script lang="ts">
  import { onMount } from 'svelte';
  import {
    GRAMS_ID,
    OUNCES_ID,
    GRAMS_PER_OUNCE,
    millilitrePortion,
    portionChoices,
    portionLabel,
    type Portion,
  } from './portions';

  let {
    portions,
    portionId = $bindable(),
    quantity = $bindable(),
    group = 'portion',
    onChange,
    focusQuantity = false,
  }: {
    portions: Portion[];
    portionId: string;
    quantity: number;
    group?: string;
    onChange?: (portionId: string, quantity: number) => void;
    /** Put the cursor in the quantity on arrival, ready to retype. */
    focusQuantity?: boolean;
  } = $props();
  let quantityInput: HTMLInputElement;
  onMount(() => {
    if (focusQuantity) quantityInput.focus({ preventScroll: true });
  });

  let choices = $derived(portionChoices(portions));
  let selected = $derived(portions.find((p) => p.id === portionId));
  let ml = $derived(millilitrePortion(portions));
  let touchEditing = $state(false);

  function editQuantity(event: FocusEvent) {
    if (!window.matchMedia('(pointer: coarse)').matches) return;
    touchEditing = true;
    const input = event.currentTarget as HTMLInputElement;
    // Number inputs do not support text selection; keep numeric parsing explicit.
    input.type = 'text';
    input.select();
  }

  function choose(id: string) {
    if (id === portionId) return;
    const grams = (selected?.grams ?? 1) * quantity;
    quantity =
      id === GRAMS_ID
        ? grams || 100
        : id === OUNCES_ID
          ? (grams || 100) / GRAMS_PER_OUNCE
          : id === ml?.id
            ? (grams || 100) / ml.grams
            : 1;
    portionId = id;
    onChange?.(portionId, quantity);
  }
</script>

<fieldset class="portion-picker">
  <legend>Portion</legend>
  <div class="portion-pills">
    {#each choices as choice (choice.id)}
      <label class:active={portionId === choice.id}>
        <input
          type="radio"
          name={group}
          value={choice.id}
          checked={portionId === choice.id}
          onchange={() => choose(choice.id)}
        />
        {portionLabel(choice)}
      </label>
    {/each}
  </div>
</fieldset>
<label
  >{portionId === GRAMS_ID
    ? 'Amount (g)'
    : portionId === OUNCES_ID
      ? 'Amount (oz)'
      : portionId === ml?.id
        ? 'Amount (mL)'
        : 'Quantity'}
  <input
    bind:this={quantityInput}
    type={touchEditing ? 'text' : 'number'}
    inputmode="decimal"
    min="0.01"
    step="any"
    required
    value={Number.isFinite(quantity) ? quantity : ''}
    onfocus={editQuantity}
    onblur={() => (touchEditing = false)}
    oninput={(event) => {
      const value = event.currentTarget.value.trim();
      quantity = value === '' ? NaN : Number(value);
      onChange?.(portionId, quantity);
    }}
  />
</label>
