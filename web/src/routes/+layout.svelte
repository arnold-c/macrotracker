<script lang="ts">
  import '@fontsource-variable/inter';
  import '@fontsource-variable/cormorant-garamond';
  import '../app.css';
  import KeyboardShortcuts from '$lib/ui/KeyboardShortcuts.svelte';
  import AuthGate from '$lib/accounts/AuthGate.svelte';
  import { setContext } from 'svelte';
  import { beforeNavigate } from '$app/navigation';
  import {
    enterProgressReports,
    progressChartViewKey,
    type ProgressChartSession,
  } from '$lib/progress/progress-chart-view';

  const chartSession: ProgressChartSession = { view: null };
  setContext(progressChartViewKey, chartSession);
  beforeNavigate(({ from, to }) => {
    enterProgressReports(
      chartSession,
      from?.url.pathname ?? '',
      to?.url.pathname ?? '',
    );
  });
  let { children } = $props();
</script>

<AuthGate {children} />
<KeyboardShortcuts />
