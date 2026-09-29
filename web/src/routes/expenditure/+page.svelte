<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import ProgressTabs from '$lib/ProgressTabs.svelte';
  import { api, localDay } from '$lib/api';

  interface Point { date: string; kcal: number | null; intake_kcal: number | null }
  let points = $state<Point[]>([]);
  let error = $state('');
  let loading = $state(true);
  onMount(() => {
    api<Point[]>(`/expenditure?date=${localDay(new Date())}`)
      .then((result) => { points = result.slice(-90); })
      .catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load expenditure'; })
      .finally(() => { loading = false; });
  });

  let known = $derived(points.flatMap((point) => [point.kcal, point.intake_kcal]).filter((n): n is number => n !== null));
  let low = $derived(known.length ? Math.max(0, Math.min(...known) - 250) : 0);
  let high = $derived(known.length ? Math.max(...known) + 250 : 1);
  function lines(key: 'kcal' | 'intake_kcal'): string[] {
    const segments: string[] = [];
    let current: string[] = [];
    points.forEach((point, index) => {
      const value = point[key];
      if (value === null) {
        if (current.length) segments.push(current.join(' '));
        current = [];
      } else {
        const x = points.length === 1 ? 150 : index * 300 / (points.length - 1);
        current.push(`${x},${120 - (value - low) * 120 / (high - low)}`);
      }
    });
    if (current.length) segments.push(current.join(' '));
    return segments;
  }
  let estimateLines = $derived(lines('kcal'));
  let intakeLines = $derived(lines('intake_kcal'));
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
      <svg viewBox="0 0 300 120" role="img" aria-label="Green expenditure trend and orange logged calorie intake" class="chart" preserveAspectRatio="none">
        {#each intakeLines as line}<polyline fill="none" stroke="#c16e33" stroke-width="1.5" points={line} />{/each}
        {#each estimateLines as line}<polyline fill="none" stroke="#2c633a" stroke-width="2" points={line} />{/each}
      </svg>
      <div class="chart-caption"><span>{points[0].date}</span><span>{points.at(-1)?.date}</span></div>
      <p><span class="swatch expenditure"></span> Data estimate · <span class="swatch intake"></span> Logged calories</p>
    </section>
  {/if}
</main>
