<script lang="ts">
  import { Check, Plus } from '@lucide/svelte';
  import { onDestroy } from 'svelte';

  let {
    name,
    amount = '',
    disabled = false,
    onQueue,
  }: {
    name: string;
    /** What will be queued, e.g. "1.5 × 1 cup"; omitted until known. */
    amount?: string;
    disabled?: boolean;
    /** Throws or rejects when nothing was queued; the caller reports why. */
    onQueue: () => void | Promise<void>;
  } = $props();

  // Briefly confirm each add; the button stays ready for another.
  let queued = $state(false);
  let reset: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(reset));
  async function queue() {
    try {
      await onQueue();
    } catch {
      return;
    }
    queued = true;
    clearTimeout(reset);
    reset = setTimeout(() => (queued = false), 1500);
  }
</script>

<button
  type="button"
  class="queue-button"
  {disabled}
  aria-label={`Queue ${amount ? `${amount} of ` : ''}${name}`}
  title={amount ? `Queue ${amount}` : 'Queue'}
  onclick={queue}
>
  {#if queued}<Check size={20} strokeWidth={1.75} aria-hidden="true" /><span
      class="sr-only">Queued</span
    >{:else}<Plus size={20} strokeWidth={1.75} aria-hidden="true" />{/if}
</button>

<style>
  .queue-button {
    flex: none;
    display: grid;
    place-items: center;
    width: 2.75rem;
    height: 2.75rem;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius-pill);
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .queue-button:hover:not(:disabled),
  .queue-button:focus-visible {
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
