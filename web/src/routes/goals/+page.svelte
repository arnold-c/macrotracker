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

<svelte:head><title>Goals &amp; Programs · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Goals & Programs" />
  <div class="program-navigation">
    <nav aria-label="Program views">
      <a href="/goals" aria-current={!history ? 'page' : undefined}
        >Current program</a
      >
      <a href="/goals?view=programs" aria-current={history ? 'page' : undefined}
        >All programs</a
      >
    </nav>
    <a
      class="new-program"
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
    margin-bottom: 1rem;
  }
  nav {
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
  }
  nav a {
    padding: 0.6rem 0.2rem;
    border-bottom: 2px solid transparent;
  }
  nav a[aria-current='page'] {
    border-color: currentColor;
    font-weight: bold;
  }
  .new-program {
    display: grid;
    place-items: center;
    min-width: 44px;
    min-height: 44px;
    font-size: 2rem;
    text-decoration: none;
  }
</style>
