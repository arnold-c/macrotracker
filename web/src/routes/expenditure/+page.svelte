<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import ProgressTabs from '$lib/ProgressTabs.svelte';
  import TimeChart from '$lib/TimeChart.svelte';
  import { api, localDay } from '$lib/api';
  import { expenditureSeries } from '$lib/report-series';

  interface Point { date: string; kcal: number | null; lower50: number | null; upper50: number | null; lower80: number | null; upper80: number | null; updated: boolean; intake_kcal: number | null; reference_kcal: number | null }
  let points = $state<Point[]>([]);
  let error = $state('');
  let loading = $state(true);
  onMount(() => {
    api<Point[]>(`/expenditure?date=${localDay(new Date())}&today=${localDay(new Date())}`)
      .then((result) => { points = result; })
      .catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load expenditure'; })
      .finally(() => { loading = false; });
  });

  let chartSeries = $derived(expenditureSeries(points));
  let latest = $derived(points.findLast((point) => point.kcal !== null));
</script>

<svelte:head><title>Expenditure · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Expenditure" />
  <ProgressTabs current="expenditure" />
  <p>Latent tissue weight, water fluctuation and expenditure are inferred from complete calorie logs and raw weigh-ins (10 days with both in 14 to begin updating). Darker orange shading is the 50% credible interval; lighter shading is the 80% interval. Both are conditional on provisional noise assumptions. When data is sparse the mean is held (dashed) while uncertainty widens, then steps to the next inferred estimate. The blue MacroFactor export is shown only as a reference and never influences the estimate or targets.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p>Loading…</p>{:else if !points.length}<p>Log weigh-ins to see your expenditure.</p>{:else}
    <section class="card" aria-label="Expenditure and calorie intake chart">
      {#if latest}<p>Latest {latest.updated ? 'inferred' : 'prior/carried'} estimate: <strong>{Math.round(latest.kcal!)} kcal/day</strong> (50%: {Math.round(latest.lower50!)}–{Math.round(latest.upper50!)}; 80%: {Math.round(latest.lower80!)}–{Math.round(latest.upper80!)}), {latest.date}</p>
      {:else}<p>Add a profile and weigh-in, or confirm a program prior, to seed expenditure.</p>{/if}
      <TimeChart series={chartSeries} unit="kcal" />
    </section>
  {/if}
</main>
