<script lang="ts">
  // Inter with its optical-size axis: display cuts for headings and figures.
  import '@fontsource-variable/inter/opsz.css';
  import '../app.css';
  import KeyboardShortcuts from '$lib/ui/KeyboardShortcuts.svelte';
  import { provideShortcutHelp } from '$lib/ui/shortcut-help';
  import AuthGate from '$lib/accounts/AuthGate.svelte';
  import { onMount, setContext } from 'svelte';
  import { startTheme } from '$lib/ui/theme';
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
  onMount(startTheme);
  let shortcuts: KeyboardShortcuts;
  provideShortcutHelp(() => shortcuts.showHelp());
  let { children } = $props();
</script>

<AuthGate {children} />
<KeyboardShortcuts bind:this={shortcuts} />
