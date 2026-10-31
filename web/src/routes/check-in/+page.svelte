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
    checkInHistory,
    decideWeeklyTargets,
    describeChange,
    macroChanges,
    previewWeeklyTargets,
    weeklyReview,
    type CheckInDecision,
    type CheckInHistoryEntry,
    type CheckInPreview,
    type CheckInTarget,
    type Macros,
  } from '$lib/progress/weekly-check-in';

  let week = $state('');
  let calculatedOn = $state('');
  let report = $state<ProgramReport | null>(null);
  let target = $state<CheckInTarget | null>(null);
  let preview = $state<CheckInPreview | null>(null);
  let history = $state<CheckInHistoryEntry[]>([]);
  let error = $state('');
  let suggestionError = $state('');
  let loading = $state(true);
  let busy = $state(false);
  let review = $derived(weeklyReview(report, week, calculatedOn || week));
  // This program's decision for the current week, if any.
  let decided = $derived(
    history.find(
      (entry) =>
        entry.week_start === week && entry.goal_id === report?.summary.id,
    ),
  );

  onMount(() => {
    void (async () => {
      try {
        const today = localDay(new Date());
        calculatedOn = today;
        const preference = await api<{ week_start: WeekStart }>('/preferences');
        week = weekOf(today, preference.week_start)[0];
        [report, target, history] = await Promise.all([
          currentProgramReport(today),
          apiOptional<CheckInTarget>(
            `/targets/${today}${reportQuery({}, today)}`,
          ),
          checkInHistory(),
        ]);
        await loadSuggestion();
      } catch (cause) {
        error =
          cause instanceof Error ? cause.message : 'Could not load check-in';
      } finally {
        loading = false;
      }
    })();
  });

  async function loadSuggestion() {
    suggestionError = '';
    try {
      preview = await previewWeeklyTargets(week, calculatedOn);
    } catch (cause) {
      preview = null;
      suggestionError =
        cause instanceof Error ? cause.message : 'Could not calculate targets';
    }
  }

  async function decide(decision: CheckInDecision) {
    busy = true;
    error = '';
    try {
      target = await decideWeeklyTargets(week, decision, calculatedOn);
      history = await checkInHistory();
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not save targets';
    } finally {
      busy = false;
    }
  }
</script>

{#snippet macros(values: Macros)}
  <p><strong>{Math.round(values.calories)} kcal/day</strong></p>
  <p>
    Protein {Math.round(values.protein_g)} g · Carbs {Math.round(
      values.carbohydrate_g,
    )} g · Fat {Math.round(values.fat_g)} g
  </p>
{/snippet}

{#snippet changes(suggested: Macros, previous: Macros | null)}
  {#if previous}
    <ul class="check-in-changes">
      {#each macroChanges(suggested, previous) as change}<li>
          {describeChange(change)}
        </li>{/each}
    </ul>
  {:else}<p>
      Suggested {Math.round(suggested.calories)} kcal · Protein {Math.round(
        suggested.protein_g,
      )} g · Carbs {Math.round(suggested.carbohydrate_g)} g · Fat {Math.round(
        suggested.fat_g,
      )} g, with no earlier targets to compare.
    </p>{/if}
{/snippet}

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
    <section class="card" aria-label="Suggested targets">
      <h2>Suggested calorie and macro goals</h2>
      {#if suggestionError}<p class="error" role="alert">
          {suggestionError}
        </p>{:else if preview}
        {@render macros(preview.suggested)}
        <h3>Compared with your current targets</h3>
        {@render changes(preview.suggested, preview.previous)}
        <div class="check-in-actions">
          <button
            type="button"
            class="action"
            onclick={() => decide('accepted')}
            disabled={busy || !week}>Accept suggestion</button
          >
          <button
            type="button"
            onclick={() => decide('rejected')}
            disabled={busy || !week || !preview.previous}
            >Keep current targets</button
          >
        </div>
      {/if}
      {#if decided}<p role="status">
          {decided.decision === 'accepted'
            ? "Suggestion accepted: this week's targets are updated."
            : 'Suggestion rejected: your earlier targets are kept for this week.'}
        </p>{/if}
      <p>
        The suggestion uses the program active today and evidence through
        yesterday, including recent weigh-ins recorded this week. A program
        beginning today uses its confirmed starting expenditure prior. Your
        current targets are those in effect the day before this week; keeping
        them saves them for this week. Earlier programs and their saved targets
        remain unchanged.
      </p>
    </section>
    {#if target}<section class="card" aria-label="Targets in effect today">
        <h2>Targets in effect today</h2>
        {@render macros(target)}
      </section>{/if}
    <section class="card" aria-label="Past check-in decisions">
      <h2>Past decisions</h2>
      {#if history.length}
        <ul class="check-in-history">
          {#each history as entry (`${entry.goal_id}:${entry.week_start}`)}
            <li>
              <strong
                >Week of {entry.week_start} · {entry.decision === 'accepted'
                  ? 'Accepted'
                  : 'Rejected'}</strong
              >
              <small>on {entry.decided_on}</small>
              {@render changes(entry.suggested, entry.previous)}
            </li>
          {/each}
        </ul>
      {:else}<p>No check-in decisions yet.</p>{/if}
    </section>
    <a href="/goals">Goals &amp; Programs</a>
  {/if}
</main>

<style>
  .check-in-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .check-in-history {
    list-style: none;
    padding: 0;
    display: grid;
    gap: 0.75rem;
  }
  .check-in-changes {
    margin: 0.25rem 0 0;
  }
</style>
