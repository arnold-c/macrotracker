<script lang="ts">
  import { page } from '$app/state';
  import { shortcutKeysFor } from './shortcuts';

  let { href }: { href: string } = $props();
  const keys = $derived(shortcutKeysFor(href, page.url.pathname));
</script>

<!-- Visual reminder only; the ? help dialog is the accessible listing. -->
{#if keys}<span class="shortcut-hint" aria-hidden="true"
    >{#each keys as key}<kbd>{key}</kbd>{/each}</span
  >{/if}

<style>
  /* Desktop with a pointer only: phones and tablets rarely have a keyboard. */
  .shortcut-hint {
    display: none;
  }
  @media (min-width: 900px) and (hover: hover) {
    .shortcut-hint {
      display: inline-flex;
      gap: 0.15rem;
      color: var(--ink-soft);
      font-weight: 400;
    }
  }
  kbd {
    min-width: 1.2rem;
    padding: 0 0.25rem;
    border: 1px solid var(--hairline-strong);
    border-radius: 0.25rem;
    font: inherit;
    font-size: 0.6rem;
    line-height: 1.4;
    text-align: center;
  }
</style>
