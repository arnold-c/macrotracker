<script lang="ts">
  import { reportQuery } from '$lib/api';
  import { onMount } from 'svelte';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import { api, apiOptional, localDay, moveDay } from '$lib/api';
  import { weekOf, type WeekStart } from '$lib/diary/diary-calendar';
  import {
    currentProgramReport,
    type ProgramReport,
  } from '$lib/progress/progress-summary';
  import {
    confirmWeeklyTargets,
    weeklyReview,
    type CheckInTarget,
  } from '$lib/progress/weekly-check-in';

  let week = $state('');
  let calculatedOn = $state('');
  let report = $state<ProgramReport | null>(null);
  let target = $state<CheckInTarget | null>(null);
  let previousTarget = $state<CheckInTarget | null>(null);
  let error = $state('');
  let loading = $state(true);
  let busy = $state(false);
  let saved = $state(false);
  let review = $derived(weeklyReview(report, week, calculatedOn || week));

  onMount(() => {
    void (async () => {
      try {
        const today = localDay(new Date());
        calculatedOn = today;
        const preference = await api<{ week_start: WeekStart }>('/preferences');
        week = weekOf(today, preference.week_start)[0];
        [report, target, previousTarget] = await Promise.all([
          currentProgramReport(today),
          apiOptional<CheckInTarget>(
            `/targets/${today}${reportQuery({}, today)}`,
          ),
          apiOptional<CheckInTarget>(
            `/targets/${moveDay(week, -1)}${reportQuery({}, today)}`,
          ),
        ]);
        saved = target?.source === 'weekly' && target.week_start === week;
      } catch (cause) {
        error =
          cause instanceof Error ? cause.message : 'Could not load check-in';
      } finally {
        loading = false;
      }
    })();
  });

  async function confirm() {
    busy = true;
    error = '';
    try {
      calculatedOn = localDay(new Date());
      target = await confirmWeeklyTargets(week, calculatedOn);
      saved = true;
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not calculate targets';
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Weekly check-in · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Weekly check-in" />
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p role="status">Loading…</p>{:else}
    <h2>Week of {week}</h2>
    <p>
      Calculation date {calculatedOn} · evidence through {moveDay(
        calculatedOn,
        -1,
      )}
    </p>
    <section class="card">
      <h2>
        {report?.summary.started_on === calculatedOn
          ? 'Starting expenditure prior'
          : 'Expenditure estimate'}
      </h2>
      <p>
        {review.expenditure.current === null
          ? 'Unavailable'
          : `${Math.round(review.expenditure.current)} kcal/day`}
      </p>
      <p>
        {review.expenditure.direction} relative to last week{review.expenditure
          .change === null
          ? ''
          : ` (${Math.round(review.expenditure.change)} kcal/day)`}.
      </p>
      <h2>Trend weight</h2>
      <p>
        {review.weight.current === null
          ? 'Unavailable'
          : `${review.weight.current.toFixed(2)} kg`}
      </p>
      <p>
        {review.weight.direction} relative to last week{review.weight.change ===
        null
          ? ''
          : ` (${review.weight.change.toFixed(2)} kg)`}.
      </p>
    </section>
    <section class="card">
      <h2>{saved ? 'Confirmed' : 'Current'} calorie and macro goals</h2>
      {#if target}
        <p><strong>{Math.round(target.calories)} kcal/day</strong></p>
        {#if previousTarget}<p>
            {Math.round(target.calories - previousTarget.calories)} kcal/day relative
            to the previous week's target.
          </p>{/if}
        <p>
          Protein {Math.round(target.protein_g)} g · Carbs {Math.round(
            target.carbohydrate_g,
          )} g · Fat {Math.round(target.fat_g)} g
        </p>
      {/if}
      <p>
        Confirming uses the program active today and evidence through yesterday,
        including recent weigh-ins recorded this week. A program beginning today
        uses its confirmed starting expenditure prior. Earlier programs and
        their saved targets remain unchanged.
      </p>
      <button class="action" onclick={confirm} disabled={busy || !week}
        >{busy
          ? 'Calculating…'
          : saved
            ? 'Recalculate weekly targets'
            : 'Confirm weekly targets'}</button
      >
      {#if saved}<p role="status">This week's targets are saved.</p>{/if}
    </section>
    <a href="/goals">Goals &amp; Programs</a>
  {/if}
</main>
