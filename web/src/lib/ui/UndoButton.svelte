<script lang="ts">
  import { onMount } from 'svelte';
  import { Undo2 } from '@lucide/svelte';

  /** A floating undo arrow in the bottom-right corner for `duration` ms.
   * Key it on each new action to restart its countdown. */
  let {
    message,
    onUndo,
    onExpire,
    duration = 10_000,
    disabled = false,
  }: {
    /** Announced and used as the button's accessible name. */
    message: string;
    onUndo: () => void;
    onExpire: () => void;
    duration?: number;
    disabled?: boolean;
  } = $props();

  onMount(() => {
    const timer = setTimeout(() => onExpire(), duration);
    return () => clearTimeout(timer);
  });
</script>

<div class="undo-corner" role="status">
  <span class="sr-only">{message}</span>
  <button
    type="button"
    class="undo-button"
    aria-label={`Undo: ${message}`}
    title="Undo"
    {disabled}
    onclick={onUndo}
  >
    <Undo2 size={20} strokeWidth={2} aria-hidden="true" />
    <span>Undo</span>
    <i class="undo-countdown" style:animation-duration={`${duration}ms`}></i>
  </button>
</div>

<style>
  .undo-corner {
    position: fixed;
    z-index: 21;
    right: calc(var(--nav-gap) + 1rem);
    bottom: calc(var(--nav-bottom) + var(--safe-bottom) + 1.75rem);
  }
  .undo-button {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    overflow: hidden;
    padding: 0.7rem 1rem;
    border: 0;
    border-radius: var(--radius-pill);
    background: var(--ink);
    color: var(--bg);
    font-weight: 600;
    box-shadow: var(--shadow-md);
  }
  .undo-button:hover:not(:disabled) {
    background: var(--ink);
    opacity: 0.9;
  }
  /* Shrinks over the undo window. */
  .undo-countdown {
    position: absolute;
    left: 0;
    bottom: 0;
    width: 100%;
    height: 3px;
    background: var(--accent);
    transform-origin: left;
    animation: undo-countdown linear forwards;
  }
  @keyframes undo-countdown {
    to {
      transform: scaleX(0);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .undo-countdown {
      display: none;
    }
  }
</style>
