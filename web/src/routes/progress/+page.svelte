<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import ProgressTabs from '$lib/ProgressTabs.svelte';
  import { api, amount, localDay, type TodaySummary } from '$lib/api';

  interface ExpenditurePoint { date: string; kcal: number | null }
  interface TrendPoint { date: string; kg: number }
  let summary = $state<TodaySummary | null>(null);
  let latestWeight = $state<TrendPoint | undefined>();
  let latestExpenditure = $state<ExpenditurePoint | undefined>();
  let error = $state('');
  let loading = $state(true);

  onMount(() => {
    const day = localDay(new Date());
    Promise.all([
      api<TodaySummary>(`/summary/today?date=${day}`),
      api<TrendPoint[]>('/weight-trend'),
      api<ExpenditurePoint[]>(`/expenditure?date=${day}`)
    ]).then(([today, weights, expenditure]) => {
      summary = today;
      latestWeight = weights.at(-1);
      latestExpenditure = expenditure.findLast((point) => point.kcal !== null);
    }).catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load progress'; })
      .finally(() => { loading = false; });
  });
</script>

<svelte:head><title>Progress Reports · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Progress Reports" />
  <ProgressTabs current="overview" />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p aria-live="polite">Loading…</p>{:else if summary}
    <div class="report-grid">
      <a class="card report-card" href="/weight">
        <h2>Weight trend</h2>
        {#if latestWeight}<strong>{latestWeight.kg.toFixed(1)} kg</strong><small>{latestWeight.date}</small>
        {:else}<span>Log a weigh-in to see your trend.</span>{/if}
      </a>
      <a class="card report-card" href="/expenditure">
        <h2>Expenditure</h2>
        {#if latestExpenditure}<strong>{Math.round(latestExpenditure.kcal!)} kcal/day</strong><small>Experimental data estimate · {latestExpenditure.date}</small>
        {:else}<span>Not enough complete days to estimate expenditure yet.</span>{/if}
      </a>
      <a class="card report-card" href={`/?date=${summary.date}`}>
        <h2>Today’s intake</h2>
        <strong>{summary.diary.entry_count ? `${Math.round(amount(summary.diary.nutrients, 'energy') ?? 0)} kcal` : 'No food logged'}</strong>
        <small>{summary.diary.entry_count} food entries{summary.target ? ` · ${Math.round(summary.target.calories)} kcal target` : ''}</small>
      </a>
    </div>
  {/if}
</main>
