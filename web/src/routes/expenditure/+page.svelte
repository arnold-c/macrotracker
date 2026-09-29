<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import ProgressTabs from '$lib/ProgressTabs.svelte';
  import TimeChart from '$lib/TimeChart.svelte';
  import { api, localDay } from '$lib/api';

  interface Point { date: string; kcal: number | null; intake_kcal: number | null }
  let points = $state<Point[]>([]);
  let error = $state('');
  let loading = $state(true);
  onMount(() => {
    api<Point[]>(`/expenditure?date=${localDay(new Date())}`)
      .then((result) => { points = result; })
      .catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load expenditure'; })
      .finally(() => { loading = false; });
  });

  let carried = $derived.by(() => {
    let last: number | null = null;
    return points.map((p, i) => {
      if (p.kcal !== null) { last = p.kcal; return { date: p.date, value: points[i + 1]?.kcal === null ? last : null }; }
      return { date: p.date, value: last };
    });
  });
  let chartSeries = $derived([
    { label: 'Logged calories', color: '#7951a8', intake: true, points: points.map(p => ({ date: p.date, value: p.intake_kcal })) },
    { label: 'Data estimate', color: '#db742b', points: points.map(p => ({ date: p.date, value: p.kcal })) },
    { label: 'Carried estimate', color: '#db742b', dashed: true, points: carried }
  ]);
  let latest = $derived(points.findLast((point) => point.kcal !== null));
</script>

<svelte:head><title>Expenditure · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Expenditure" />
  <ProgressTabs current="expenditure" />
  <p>Experimental data estimate from complete calorie logs and weight trend. It needs at least 14 complete intake days in 28 days; gaps remain missing, not zero. Check-in targets also use a cold-start formula when needed.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p>Loading…</p>{:else if !points.length}<p>Log weigh-ins to see your expenditure.</p>{:else}
    <section class="card" aria-label="Expenditure and calorie intake chart">
      {#if latest}<p>Latest data estimate: <strong>{Math.round(latest.kcal!)} kcal/day</strong> on {latest.date}</p>
      {:else}<p>Not enough complete days to estimate expenditure yet.</p>{/if}
      <TimeChart series={chartSeries} unit="kcal" />
    </section>
  {/if}
</main>
