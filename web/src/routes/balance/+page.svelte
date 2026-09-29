<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import ProgressTabs from '$lib/ProgressTabs.svelte';
  import TimeChart from '$lib/TimeChart.svelte';
  import { api, localDay } from '$lib/api';
  import { deficitPoints, splitEstimate, type ExpenditureDay } from '$lib/deficit';
  import { reportColors } from '$lib/report-colors';

  let days = $state<ExpenditureDay[]>([]);
  let error = $state('');
  let loading = $state(true);
  onMount(() => {
    api<ExpenditureDay[]>(`/expenditure?date=${localDay(new Date())}&today=${localDay(new Date())}`)
      .then(result => { days = result; })
      .catch(cause => { error = cause instanceof Error ? cause.message : 'Could not load calorie balance'; })
      .finally(() => { loading = false; });
  });
  let balance = $derived(deficitPoints(days));
  let lines = $derived(splitEstimate(balance));
  let chartSeries = $derived([
    { label: 'Estimated surplus (+) / deficit (−)', color: reportColors.balance, points: lines.solid,
      band: balance.map(p => p.band80), innerBand: balance.map(p => p.band50) },
    { label: 'Sparse evidence (carried expenditure)', color: reportColors.balance, dashed: true, points: lines.sparse }
  ]);
  let latest = $derived(balance.findLast(p => p.value !== null));
</script>

<svelte:head><title>Calorie Balance · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Calorie Balance" />
  <ProgressTabs current="balance" />
  <p>Logged intake minus estimated expenditure: positive is a surplus, negative is a deficit. Shading shows model-conditional 50% and 80% credible intervals; the estimate is provisional, not calibrated. Missing intake is not treated as zero. A dashed line indicates expenditure carried forward without enough evidence.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p>Loading…</p>{:else if !days.length}<p>Start a program and log food to see your calorie balance.</p>{:else}
    <section class="card" aria-label="Estimated calorie balance chart">
      {#if latest}<p>Latest estimated balance: <strong>{Math.round(latest.value!)} kcal/day</strong>, {latest.date}</p>{/if}
      <TimeChart series={chartSeries} unit="kcal" />
    </section>
  {/if}
</main>
