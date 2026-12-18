<script lang="ts">
  import {
    ChefHat,
    EllipsisVertical,
    Plus,
    RotateCcwClock,
    ScanBarcode,
    Search,
    Sparkles,
    WandSparkles,
  } from '@lucide/svelte';
  import { dismissOnOutsidePress } from '../ui/add-menu';
  import { withDiaryTime } from './food-replacement';

  let {
    date,
    time,
    queued,
    busy = false,
    onLog,
    onRecipe,
    classify = null,
    classifying = false,
    recent = null,
  }: {
    date: string;
    time: string;
    /** Foods queued for `date`. */
    queued: number;
    busy?: boolean;
    onLog: () => void;
    onRecipe: () => void;
    /** Present only while search results can be ranked by AI. */
    classify?: (() => void) | null;
    classifying?: boolean;
    /** Switches between search and recent foods once foods are queued. */
    recent?: { showing: boolean; toggle: () => void } | null;
  } = $props();

  // Mobile folds the secondary actions behind the ellipsis; desktop shows them.
  let open = $state(false);
  let more: HTMLElement;
  const menu = {
    get open() {
      return open;
    },
    set open(value: boolean) {
      open = value;
    },
    contains: (node: Node | null) => more.contains(node),
  };
  const dated = (path: string) =>
    withDiaryTime(`${path}?date=${encodeURIComponent(date)}`, time);
  function run(action: () => void) {
    open = false;
    action();
  }
</script>

<svelte:document
  onpointerdown={(event) => dismissOnOutsidePress(menu, event.target)}
/>
<div class="add-food-actions">
  <button
    type="button"
    class="add-food-action log-queued"
    disabled={busy || !queued}
    aria-label={`Log queued foods (${queued})`}
    title="Log queued foods"
    onclick={onLog}
  >
    <Plus size={22} strokeWidth={1.5} aria-hidden="true" />
    <span class="wide-label">{busy ? 'Logging…' : 'Log queued foods'}</span>
    {#if queued}<span class="queued-count" aria-hidden="true">{queued}</span
      >{/if}
  </button>
  <div class="more" bind:this={more}>
    <button
      type="button"
      class="add-food-action more-toggle"
      aria-label="More ways to add food"
      aria-expanded={open}
      aria-controls="add-food-more"
      onclick={() => (open = !open)}
    >
      <EllipsisVertical size={22} strokeWidth={1.5} aria-hidden="true" />
    </button>
    <div id="add-food-more" class="more-options" class:open>
      {#if recent}
        {@const { showing, toggle } = recent}
        <button
          type="button"
          class="add-food-action"
          onclick={() => run(toggle)}
          >{#if showing}<Search
              size={18}
              strokeWidth={1.5}
              aria-hidden="true"
            />Search{:else}<RotateCcwClock
              size={18}
              strokeWidth={1.5}
              aria-hidden="true"
            />Recent foods{/if}</button
        >
      {/if}
      <a class="add-food-action" href={dated('/scan')}
        ><ScanBarcode size={18} strokeWidth={1.5} aria-hidden="true" />Scan
        barcode</a
      >
      <a class="add-food-action" href={dated('/describe')}
        ><Sparkles size={18} strokeWidth={1.5} aria-hidden="true" />Describe
        with AI</a
      >
      <button
        type="button"
        class="add-food-action"
        disabled={busy || !queued}
        onclick={() => run(onRecipe)}
        ><ChefHat size={18} strokeWidth={1.5} aria-hidden="true" />Turn into
        recipe</button
      >
      {#if classify}
        {@const suggest = classify}
        <button
          type="button"
          class="add-food-action"
          disabled={classifying}
          onclick={() => run(suggest)}
          ><WandSparkles size={18} strokeWidth={1.5} aria-hidden="true" />{classifying
            ? 'Finding best match…'
            : 'Suggest best match'}</button
        >
      {/if}
    </div>
  </div>
</div>

<style>
  .add-food-actions {
    display: flex;
    align-items: flex-end;
    gap: 0.5rem;
  }
  .add-food-action {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--hairline-strong);
    border-radius: var(--radius-pill);
    background: var(--surface);
    color: var(--ink);
    font-size: 0.85rem;
    font-weight: 500;
    text-decoration: none;
    white-space: nowrap;
    box-shadow: var(--shadow-sm);
  }
  .add-food-action:hover:not(:disabled),
  .add-food-action:focus-visible {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .log-queued {
    position: relative;
    background: var(--accent);
    border-color: transparent;
    color: var(--on-accent);
  }
  .log-queued:hover:not(:disabled) {
    background: var(--accent-hover);
    color: var(--on-accent);
  }
  .queued-count {
    min-width: 1.25rem;
    padding: 0 0.3rem;
    border-radius: var(--radius-pill);
    background: var(--on-accent);
    color: var(--accent-ink);
    font-size: 0.75rem;
    font-weight: 700;
    text-align: center;
  }
  .more {
    position: relative;
    display: flex;
  }
  .more-toggle {
    display: none;
    justify-content: center;
    padding: 0.5rem;
  }
  .more-options {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  @media (max-width: 899.98px) {
    .wide-label {
      display: none;
    }
    .log-queued {
      padding: 0.5rem;
    }
    .queued-count {
      position: absolute;
      top: -0.5rem;
      right: -0.5rem;
      border: 1px solid var(--accent);
    }
    .more-toggle {
      display: inline-flex;
    }
    .more-options {
      position: absolute;
      z-index: 22;
      top: calc(100% + 0.25rem);
      right: 0;
      width: min(17rem, 90vw);
      flex-direction: column;
      flex-wrap: nowrap;
      gap: 0;
      padding: 0.35rem;
      border: 1px solid var(--hairline);
      border-radius: var(--radius);
      background: var(--raised);
      box-shadow: var(--shadow-pop);
    }
    .more-options:not(.open) {
      display: none;
    }
    .more-options .add-food-action {
      border: 0;
      border-radius: var(--radius-sm);
      padding: 0.7rem;
      font-size: 1rem;
      box-shadow: none;
    }
  }
</style>
