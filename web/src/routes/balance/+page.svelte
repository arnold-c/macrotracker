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
  import type { BalanceDay } from '$lib/progress/balance-target';
  import { balanceSeries } from '$lib/progress/report-series';

  let days = $state<BalanceDay[]>([]);
  let error = $state('');
  let programs = $state<ProgramSummary[]>([]);
  let programError = $state('');
  let loading = $state(true);
  onMount(() => {
    const today = localDay(new Date());
    void loadProgramTimeline(today)
      .then((value) => {
        programs = value;
      })
      .catch(() => {
        programError = 'Program spans unavailable';
      });
    api<BalanceDay[]>(
      `/expenditure${reportQuery({ date: localDay(new Date()) }, localDay(new Date()))}`,
    )
      .then((result) => {
        days = result;
      })
      .catch((cause) => {
        error =
          cause instanceof Error
            ? cause.message
            : 'Could not load calorie balance';
      })
      .finally(() => {
        loading = false;
      });
  });
  let chartSeries = $derived(balanceSeries(days, programs));
</script>

<svelte:head><title>Calorie Balance · Macro Tracker</title></svelte:head>
<main>
  <AppHeader title="Calorie Balance"
    ><ProgressTabs current="balance" /></AppHeader
  >
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p>Loading…</p>{:else if !days.length}<p>
      Start a program and log food to see your calorie balance.
    </p>{:else}
    <section aria-label="Estimated calorie balance chart">
      <TimeChart
        {...chartOptions}
        series={chartSeries}
        unit="kcal"
        {programs}
        {programError}
      />
    </section>
  {/if}
  <details class="chart-notes">
    <summary>About this chart</summary>
    <p>
      Logged intake minus estimated expenditure: positive is a surplus, negative
      is a deficit. Shading shows model-conditional 50% and 80% credible
      intervals; the estimate is provisional, not calibrated. Missing intake is
      not treated as zero. A dashed line indicates expenditure carried forward
      without enough evidence. The separate program goal line shows the planned
      deficit or surplus (goal kg/week × 7700 ÷ 7), not a saved check-in calorie
      target. Percentage goals use each day’s trend weight; unavailable weights
      leave gaps. Default maintenance is zero. Historical days use their own
      program, never today’s goal.
    </p>
  </details>
</main>
