<script lang="ts">
  import type { Snippet } from 'svelte';
  import NavMenu from './NavMenu.svelte';
  import ThemeToggle from './ThemeToggle.svelte';

  /** With children (e.g. report tabs), those replace the visible title; the
   * title stays as a screen-reader heading. */
  let {
    title,
    date,
    children,
  }: { title: string; date?: string; children?: Snippet } = $props();
</script>

<header class="app-header" class:with-tabs={children}>
  <h1 class:sr-only={children}>{title}</h1>
  {@render children?.()}
  <ThemeToggle />
</header>

<NavMenu {date} />
