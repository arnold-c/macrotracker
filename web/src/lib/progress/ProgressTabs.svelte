<script lang="ts">
  import { onMount } from 'svelte';
  let {
    current,
  }: { current: 'overview' | 'weight' | 'expenditure' | 'balance' | 'macros' } =
    $props();
  let tabs: HTMLElement;
  // On phones the bar scrolls sideways: keep the active report visible.
  onMount(() =>
    tabs
      .querySelector('[aria-current="page"]')
      ?.scrollIntoView({ block: 'nearest', inline: 'nearest' }),
  );
</script>

<nav class="report-tabs" aria-label="Progress reports" bind:this={tabs}>
  <a href="/progress" aria-current={current === 'overview' ? 'page' : undefined}
    >Overview</a
  >
  <a href="/weight" aria-current={current === 'weight' ? 'page' : undefined}
    >Weight</a
  >
  <a
    href="/expenditure"
    aria-current={current === 'expenditure' ? 'page' : undefined}>Expenditure</a
  >
  <a href="/balance" aria-current={current === 'balance' ? 'page' : undefined}
    >Calorie balance</a
  >
  <a href="/macros" aria-current={current === 'macros' ? 'page' : undefined}
    >Macros</a
  >
</nav>
