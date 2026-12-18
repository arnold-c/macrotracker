<script lang="ts">
  import { Pencil, Trash2 } from '@lucide/svelte';

  let {
    kind,
    label = kind === 'edit' ? 'Edit' : 'Remove',
    ariaLabel = label,
    href,
    onclick,
    disabled = false,
    expanded,
    controls,
    danger = false,
  }: {
    kind: 'edit' | 'delete';
    label?: string;
    ariaLabel?: string;
    href?: string;
    onclick?: () => void;
    disabled?: boolean;
    expanded?: boolean;
    controls?: string;
    danger?: boolean;
  } = $props();
</script>

{#snippet content()}
  {#if kind === 'edit'}
    <Pencil size={18} strokeWidth={1.5} aria-hidden="true" />
  {:else}
    <Trash2 size={18} strokeWidth={1.5} aria-hidden="true" />
  {/if}
  <span class="icon-label" data-label={label}>{label}</span>
{/snippet}

{#if href}
  <a class="icon-action" class:danger {href} aria-label={ariaLabel}
    >{@render content()}</a
  >
{:else}
  <button
    type="button"
    class="icon-action"
    class:danger
    {disabled}
    {onclick}
    aria-label={ariaLabel}
    aria-expanded={expanded}
    aria-controls={controls}>{@render content()}</button
  >
{/if}

<style>
  .danger {
    margin: 0;
    background: var(--danger);
    color: var(--on-status);
  }
  .danger:hover,
  .danger:focus-visible {
    background: var(--danger-hover);
  }
</style>
