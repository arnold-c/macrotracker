<script lang="ts">
  import { Circle, CircleX, Undo2 } from '@lucide/svelte';

  let {
    foodName,
    ignored,
    disabled = false,
    onclick,
  }: {
    foodName: string;
    ignored: boolean;
    disabled?: boolean;
    onclick: () => void;
  } = $props();
  const label = $derived(ignored ? 'Undo Ignore' : 'Ignore');
</script>

<button
  type="button"
  class="icon-action"
  {disabled}
  aria-label={`${label} ${foodName}${ignored ? '' : ' in future searches'}`}
  title={ignored ? 'Undo Ignore' : 'Ignore in future searches'}
  {onclick}
>
  {#if ignored}
    <span class="undo-ignore-icon" aria-hidden="true">
      <Circle size={22} />
      <span class="undo-arrow"><Undo2 size={14} /></span>
    </span>
  {:else}
    <CircleX size={22} aria-hidden="true" />
  {/if}
  <span class="icon-label" data-label={label}>{label}</span>
</button>

<style>
  .undo-ignore-icon {
    position: relative;
    display: inline-flex;
  }
  .undo-arrow {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
  }
</style>
