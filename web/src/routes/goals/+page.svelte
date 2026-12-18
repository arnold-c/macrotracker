<script lang="ts">
  import { page } from '$app/state';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import ProgramDashboard from '$lib/progress/ProgramDashboard.svelte';
  import ProgramList from '$lib/progress/ProgramList.svelte';
  let history = $derived(
    page.url.searchParams.get('view') === 'programs' ||
      page.url.hash === '#programs',
  );
</script>

<svelte:head><title>Goals &amp; Programs · Macro Tracker</title></svelte:head>
<main>
  <AppHeader title="Goals & Programs" />
  <div class="program-navigation">
    <nav class="report-tabs" aria-label="Program views">
      <a href="/goals" aria-current={!history ? 'page' : undefined}
        >Current program</a
      >
      <a href="/goals?view=programs" aria-current={history ? 'page' : undefined}
        >All programs</a
      >
    </nav>
    <a
      class="icon-button accent new-program"
      href="/programs/new"
      aria-label="Start a new program"
      title="Start a new program">+</a
    >
  </div>
  {#if history}
    <ProgramList />
  {:else}
    <ProgramDashboard />
  {/if}
</main>

<style>
  .program-navigation {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    margin-bottom: 1.25rem;
  }
  .program-navigation nav {
    margin: 0;
  }
  .new-program {
    font-size: 1.5rem;
    font-weight: 400;
    line-height: 1;
  }
</style>
