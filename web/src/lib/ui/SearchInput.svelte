<script lang="ts">
  import { X } from '@lucide/svelte';
  import type { HTMLInputAttributes } from 'svelte/elements';

  /** A labelled search box with its own clear button. Browsers only draw a
   * clear button on desktop (and not at all on iOS), so every search box
   * draws this one instead and hides the browser's. Other attributes and
   * handlers pass through to the input. */
  let {
    label,
    value = $bindable(''),
    input = $bindable(),
    onClear = () => {},
    ...attributes
  }: Omit<HTMLInputAttributes, 'type' | 'value' | 'id'> & {
    label: string;
    value: string;
    /** The input element, e.g. to focus it. */
    input?: HTMLInputElement;
    /** Called after the clear button empties the box. */
    onClear?: () => void;
  } = $props();

  const id = $props.id();

  function clear() {
    value = '';
    onClear();
    input?.focus();
  }
</script>

<label for={id}>{label}</label>
<div class="search-input">
  <input {...attributes} {id} type="search" bind:this={input} bind:value />
  {#if value}
    <!-- Keeping focus in the box keeps a phone's keyboard open. -->
    <button
      type="button"
      class="clear-search"
      aria-label="Clear search"
      title="Clear search"
      onpointerdown={(event) => event.preventDefault()}
      onclick={clear}><X size={18} aria-hidden="true" /></button
    >
  {/if}
</div>

<style>
  /* The input sits beside its label rather than inside it, so it mirrors
     the label's size it used to inherit. */
  .search-input {
    position: relative;
    margin: 0.4rem 0 1rem;
    font-size: 0.85rem;
  }
  .search-input input {
    margin: 0;
    padding-right: 2.75rem;
  }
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
</style>
