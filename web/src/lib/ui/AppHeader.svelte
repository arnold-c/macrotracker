<script lang="ts">
  import type { Snippet } from 'svelte';
  import NavMenu from './NavMenu.svelte';
  import ThemeToggle from './ThemeToggle.svelte';

  /** With children (e.g. report tabs), those replace the visible title; the
   * title stays as a screen-reader heading. The light/dark toggle only
   * appears where asked for (Settings). */
  let {
    title,
    date,
    themeToggle = false,
    children,
  }: {
    title: string;
    date?: string;
    themeToggle?: boolean;
    children?: Snippet;
  } = $props();
</script>

<header class="app-header" class:with-tabs={children}>
  <h1 class:sr-only={children}>{title}</h1>
  {@render children?.()}
  {#if themeToggle}<ThemeToggle />{/if}
</header>

<NavMenu {date} />
