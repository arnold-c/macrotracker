<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  onMount(() => {
    void goto('/settings', { replaceState: true });
  });
</script>

<svelte:head><title>Settings · Fitness Tracker</title></svelte:head>
<main>
  <p>Import and backups have moved to <a href="/settings">Settings</a>.</p>
</main>
