<script lang="ts">
  import NavMenu from './NavMenu.svelte';

  let { title, date }: { title: string; date?: string } = $props();
</script>

<header class="app-header">
  <h1>{title}</h1>
</header>

<NavMenu {date} />
