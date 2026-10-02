<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import { api, apiOptional, localDay, moveDay } from '$lib/api';
  import { weekOf, type WeekStart } from '$lib/diary-calendar';
  import { currentProgramReport, type ProgramReport } from '$lib/progress-summary';
  import { weeklyReview, type CheckInTarget } from '$lib/weekly-check-in';

  let week = $state('');
  let report = $state<ProgramReport | null>(null);
  let target = $state<CheckInTarget | null>(null);
  let previousTarget = $state<CheckInTarget | null>(null);
  let error = $state('');
  let loading = $state(true);
  let busy = $state(false);
  let saved = $state(false);
  let review = $derived(weeklyReview(report, week));

  onMount(() => {
    void (async () => {
      try {
        const today = localDay(new Date());
        const preference = await api<{ week_start: WeekStart }>('/preferences');
        week = weekOf(today, preference.week_start)[0];
        [report, target, previousTarget] = await Promise.all([
          currentProgramReport(moveDay(week, -1)),
          apiOptional<CheckInTarget>(`/targets/${today}`),
          apiOptional<CheckInTarget>(`/targets/${moveDay(week, -1)}`)
        ]);
        saved = target?.source === 'weekly' && target.week_start === week;
      } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not load check-in'; }
      finally { loading = false; }
    })();
  });

  async function confirm() {
    busy = true;
    error = '';
    try {
      target = await api<CheckInTarget>(`/check-ins/${week}`, { method: 'POST' });
      saved = true;
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not calculate targets'; }
    finally { busy = false; }
  }
</script>

<svelte:head><title>Weekly check-in · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Weekly check-in" />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p role="status">Loading…</p>{:else}
    <h2>Week of {week}</h2>
    <section class="card">
      <h2>Expenditure estimate</h2>
      <p>{review.expenditure.current === null ? 'Unavailable' : `${Math.round(review.expenditure.current)} kcal/day`}</p>
      <p>{review.expenditure.direction} relative to last week{review.expenditure.change === null ? '' : ` (${Math.round(review.expenditure.change)} kcal/day)`}.</p>
      <h2>Trend weight</h2>
      <p>{review.weight.current === null ? 'Unavailable' : `${review.weight.current.toFixed(2)} kg`}</p>
      <p>{review.weight.direction} relative to last week{review.weight.change === null ? '' : ` (${review.weight.change.toFixed(2)} kg)`}.</p>
    </section>
    <section class="card">
      <h2>{saved ? 'Confirmed' : 'Current'} calorie and macro goals</h2>
      {#if target}
        <p><strong>{Math.round(target.calories)} kcal/day</strong></p>
        {#if previousTarget}<p>{Math.round(target.calories - previousTarget.calories)} kcal/day relative to the previous week's target.</p>{/if}
        <p>Protein {Math.round(target.protein_g)} g · Carbs {Math.round(target.carbohydrate_g)} g · Fat {Math.round(target.fat_g)} g</p>
      {/if}
      <p>Confirming uses your program's expenditure through the day before check-in and its weight-change rate to set this week's daily calorie and macro goals. A recent weigh-in and an active program are required.</p>
      <button class="action" onclick={confirm} disabled={busy || !week}>{busy ? 'Calculating…' : saved ? 'Recalculate weekly targets' : 'Confirm weekly targets'}</button>
      {#if saved}<p role="status">This week's targets are saved.</p>{/if}
    </section>
    <a href="/goals">Goals &amp; Programs</a>
  {/if}
</main>
