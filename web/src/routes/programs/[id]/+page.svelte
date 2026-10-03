<script lang="ts">
  import { page } from '$app/state';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import ProgramDashboard from '$lib/progress/ProgramDashboard.svelte';
</script>

<svelte:head><title>Program dashboard · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Program dashboard" />
  <a href="/goals?view=programs">← All programs</a> ·
  <a href="/progress">Main progress reports</a>
  <ProgramDashboard id={page.params.id} />
</main>
