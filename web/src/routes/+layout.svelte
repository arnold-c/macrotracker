<script lang="ts">
  import '@fontsource-variable/inter';
  import '@fontsource-variable/cormorant-garamond';
  import '../app.css';
  import AuthGate from '$lib/AuthGate.svelte';
  let { children } = $props();
</script>

<AuthGate {children} />
