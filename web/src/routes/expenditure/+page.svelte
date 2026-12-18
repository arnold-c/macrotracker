<script lang="ts">
  import { reportChartOptions } from '$lib/progress/progress-chart-view';
  const chartOptions = reportChartOptions();
  import { reportQuery } from '$lib/api';
  import { onMount } from 'svelte';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import ProgressTabs from '$lib/progress/ProgressTabs.svelte';
  import TimeChart from '$lib/progress/charts/TimeChart.svelte';
  import { api, localDay } from '$lib/api';
  import { expenditureSeries } from '$lib/progress/report-series';
  import ExpenditureSummary from '$lib/progress/ExpenditureSummary.svelte';
  import {
    loadProgramTimeline,
    type ProgramReport,
  } from '$lib/progress/progress-summary';
  import type { WeekStart } from '$lib/diary/diary-calendar';
  import type { DatePeriod } from '$lib/progress/charts/chart-ranges';
  let displayed = $state<DatePeriod | null>(null);
  let programs = $state<ProgramReport['summary'][]>([]);
  let programError = $state('');
  let weekStart = $state<WeekStart>('monday');

  interface Point {
    date: string;
    kcal: number | null;
    lower50: number | null;
    upper50: number | null;
    lower80: number | null;
    upper80: number | null;
    updated: boolean;
    intake_kcal: number | null;
    reference_kcal: number | null;
  }
  let points = $state<Point[]>([]);
  let error = $state('');
  let loading = $state(true);
  onMount(() => {
    const today = localDay(new Date());
    const timeline = loadProgramTimeline(today);
    void timeline.then((value) => { programs = value; })
      .catch(() => { programError = 'Program spans unavailable'; });
    Promise.all([
      api<Point[]>(`/expenditure${reportQuery({ date: today }, today)}`),
      api<{ week_start: WeekStart }>('/preferences'),
    ])
      .then(([result, preference]) => {
        points = result;
        weekStart = preference.week_start;
      })
      .catch((cause) => {
        error =
          cause instanceof Error ? cause.message : 'Could not load expenditure';
      })
      .finally(() => {
        loading = false;
      });
  });

  let chartSeries = $derived(expenditureSeries(points));
  let latest = $derived(points.findLast((point) => point.kcal !== null));
</script>

<svelte:head><title>Expenditure · Macro Tracker</title></svelte:head>
<main>
  <AppHeader title="Expenditure"
    ><ProgressTabs current="expenditure" /></AppHeader
  >
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p>Loading…</p>{:else if !points.length}<p>
      Log weigh-ins to see your expenditure.
    </p>{:else}
    <section aria-label="Expenditure and calorie intake chart">
      {#if !latest}<p>
          Add a profile and weigh-in, or confirm a program prior, to seed
          expenditure.
        </p>{/if}
      <TimeChart
        {...chartOptions}
        series={chartSeries}
        unit="kcal"
        {programs}
        {programError}
        bind:visiblePeriod={displayed}
      />
      {#if displayed}
        <ExpenditureSummary
          {points}
          start={displayed.start}
          end={displayed.end}
          {weekStart}
        />
        <p>
          Program progress is summarised on <a href="/goals?view=programs"
            >Goals &amp; Programs</a
          >.
        </p>
      {/if}
    </section>
  {/if}
  <details class="chart-notes">
    <summary>About this chart</summary>
    <p>
      Latent tissue weight, water fluctuation and expenditure are inferred from
      complete calorie logs and raw weigh-ins (10 days with both in 14 to begin
      updating). Darker orange shading is the 50% credible interval; lighter
      shading is the 80% interval. Both are conditional on provisional noise
      assumptions. When data is sparse the mean is held (dashed) while
      uncertainty widens, then steps to the next inferred estimate. The blue
      MacroFactor export is shown only as a reference and never influences the
      estimate or targets.
    </p>
  </details>
</main>
