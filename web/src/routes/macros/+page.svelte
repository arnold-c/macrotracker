<script lang="ts">
  import { reportChartOptions } from '$lib/progress/progress-chart-view';
  const chartOptions = reportChartOptions();
  import { loadProgramTimeline } from '$lib/progress/progress-summary';
  import type { ProgramSummary } from '$lib/progress/programs';
  import { reportQuery } from '$lib/api';
  import { onMount } from 'svelte';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import ProgressTabs from '$lib/progress/ProgressTabs.svelte';
  import TimeChart from '$lib/progress/charts/TimeChart.svelte';
  import { api, localDay } from '$lib/api';
  import {
    macroReports,
    macroSeries,
    type MacroDay,
  } from '$lib/progress/macro-progress';
  let days = $state<MacroDay[]>([]);
  let balance = $state(false);
  let loading = $state(true);
  let error = $state('');
  let programs = $state<ProgramSummary[]>([]);
  let programError = $state('');
  let window = $state<{ start: number; end: number } | null>(null);
  onMount(() => {
    const today = localDay(new Date());
    void loadProgramTimeline(today).then((value) => { programs = value; })
      .catch(() => { programError = 'Program spans unavailable'; });
    void api<MacroDay[]>(`/diary/macros${reportQuery({ date: today }, today)}`)
      .then((result) => (days = result))
      .catch(
        (cause) =>
          (error =
            cause instanceof Error
              ? cause.message
              : 'Could not load macro progress'),
      )
      .finally(() => (loading = false));
  });
</script>

<svelte:head
  ><title>Macronutrient progress · Macro Tracker</title></svelte:head
>
<main>
  <AppHeader title="Macronutrient progress"
    ><ProgressTabs current="macros" /></AppHeader
  >
  <button
    type="button"
    class="quiet"
    aria-pressed={balance}
    onclick={() => (balance = !balance)}
  >
    {balance ? 'Show daily intake and target' : 'Show deficit / surplus'}
  </button>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p role="status">Loading…</p>{:else if !days.length}<p>
      Log food to see macronutrient progress.
    </p>{:else}
    {#each macroReports as macro}
      <section aria-label={`${macro.label} progress chart`}>
        <h2>
          {macro.label} · {balance
            ? 'Deficit / surplus'
            : 'Daily intake versus target'}
        </h2>
        <TimeChart {...chartOptions}
          series={macroSeries(days, macro.key, balance, macro.color)}
          unit="g"
          {programs}
          {programError}
          bind:sharedWindow={window}
        />
      </section>
    {/each}
    <p>
      Targets follow the program and confirmed check-in applicable to each day.
      Missing or explicitly incomplete intake stays blank; today's intake is
      provisional. Positive balance is above target and negative balance is
      below it.
    </p>
  {/if}
</main>
