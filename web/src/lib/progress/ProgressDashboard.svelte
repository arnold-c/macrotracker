<script lang="ts">
  import { reportQuery } from '$lib/api';
  import { onMount } from 'svelte';
  import {
    Scale,
    Activity,
    ArrowLeftRight,
    Utensils,
    ArrowUpRight,
  } from '@lucide/svelte';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import ProgressTabs from '$lib/progress/ProgressTabs.svelte';
  import { api, amount, localDay, type TodaySummary } from '$lib/api';
  import { sparklineSegments } from '$lib/progress/sparkline';
  import { deficitPoints, type ExpenditureDay } from '$lib/progress/deficit';
  import { reportColors } from '$lib/progress/report-colors';
  import ProgramStrip from '$lib/progress/ProgramStrip.svelte';
  import type { ProgramSpan } from '$lib/progress/programs';
  import {
    chartRanges,
    type PresetRange,
  } from '$lib/progress/charts/chart-ranges';
  import { acceptsShortcut } from '$lib/ui/shortcuts';
  import {
    defaultOverviewRange,
    inOverviewRange,
    overviewRangeLabels,
    readOverviewRange,
    saveOverviewRange,
  } from '$lib/progress/overview-range';
  let programs = $state<ProgramSpan[]>([]);

  import type { TrendPoint } from './weigh-ins';
  const today = localDay(new Date());
  let range = $state<PresetRange>(defaultOverviewRange);
  let summary = $state<TodaySummary | null>(null);
  let allWeights = $state<TrendPoint[]>([]);
  let allExpenditure = $state<ExpenditureDay[]>([]);
  let weights = $derived(inOverviewRange(allWeights, range, today));
  let expenditure = $derived(inOverviewRange(allExpenditure, range, today));
  let period = $derived(overviewRangeLabels[range]);
  // Distinguish an empty period from having no estimates at all.
  let hasExpenditure = $derived(
    allExpenditure.some((point) => point.kcal !== null),
  );
  let hasBalance = $derived(
    deficitPoints(allExpenditure).some((point) => point.value !== null),
  );
  let error = $state('');
  let loading = $state(true);
  function choose(option: PresetRange) {
    range = option;
    saveOverviewRange(option);
  }
  function rangeKey(event: KeyboardEvent) {
    const option = chartRanges[Number(event.key) - 1];
    if (!option || !acceptsShortcut(event)) return;
    event.preventDefault();
    choose(option);
  }
  let latestWeight = $derived(weights.at(-1));
  let latestExpenditure = $derived(
    expenditure.findLast((point) => point.kcal !== null),
  );
  let weightLines = $derived(
    sparklineSegments(weights.map((point) => point.kg)),
  );
  let expenditureLines = $derived(
    sparklineSegments(expenditure.map((point) => point.kcal)),
  );
  let balance = $derived(deficitPoints(expenditure));
  let latestBalance = $derived(
    balance.findLast((point) => point.value !== null),
  );
  let balanceLines = $derived(
    sparklineSegments(balance.map((point) => point.value)),
  );

  onMount(() => {
    range = readOverviewRange();
    const query = reportQuery({ date: today }, today);
    Promise.all([
      api<TodaySummary>(`/summary/today${query}`),
      api<TrendPoint[]>(`/weight-trend${query}`),
      api<ExpenditureDay[]>(`/expenditure${query}`),
      api<ProgramSpan[]>(`/programs?date=${today}`),
    ])
      .then(([todaySummary, weightPoints, expenditurePoints, spans]) => {
        programs = spans;
        summary = todaySummary;
        allWeights = weightPoints;
        allExpenditure = expenditurePoints;
      })
      .catch((cause) => {
        error =
          cause instanceof Error ? cause.message : 'Could not load progress';
      })
      .finally(() => {
        loading = false;
      });
  });
</script>

{#snippet spark(lines: string[], label: string, color: string, yTitle: string)}
  <div class="spark" style:color>
    <span class="y-title">{yTitle}</span>
    <div class="plot">
      <svg
        viewBox="0 0 300 90"
        role="img"
        aria-label={label}
        class="report-chart"
        preserveAspectRatio="none"
      >
        {#each lines as line}
          {#if line.includes(' ')}<polyline
              fill="none"
              stroke="currentColor"
              stroke-width="1.5"
              vector-effect="non-scaling-stroke"
              points={line}
            />
          {:else}<circle
              cx={Number(line.split(',')[0])}
              cy={Number(line.split(',')[1])}
              r="3"
              fill="currentColor"
            />{/if}
        {/each}
      </svg>
    </div>
    <span class="x-title">Date</span>
  </div>
{/snippet}

<svelte:head><title>Progress Reports · Macro Tracker</title></svelte:head>
<svelte:window onkeydown={rangeKey} />
<main>
  <AppHeader title="Progress Reports"
    ><ProgressTabs current="overview" /></AppHeader
  >
  <div class="range-presets" role="group" aria-label="Overview period">
    {#each chartRanges as option}<button
        type="button"
        class:active={range === option}
        aria-pressed={range === option}
        onclick={() => choose(option)}>{option}</button
      >{/each}
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p aria-live="polite">Loading…</p>{:else if summary}
    <div class="report-grid">
      <a
        class="card report-card"
        href="/weight"
        aria-label="View weight report"
      >
        <h2>
          <Scale size={20} strokeWidth={1.5} aria-hidden="true" />Weight trend ·
          {period}<ArrowUpRight
            class="open"
            size={18}
            strokeWidth={1.5}
            aria-hidden="true"
          />
        </h2>
        {#if latestWeight}
          <strong>{latestWeight.kg.toFixed(1)} kg</strong>
          {@render spark(
            weightLines,
            'Weight trend',
            reportColors.weight,
            'Weight (kg)',
          )}
          <ProgramStrip
            {programs}
            start={weights[0].date}
            end={latestWeight.date}
          />
          <small>{weights[0].date} – {latestWeight.date}</small>
        {:else}<span
            >{allWeights.length
              ? 'No weight trend in this period.'
              : 'Log a weigh-in to see your trend.'}</span
          >{/if}
      </a>
      <a
        class="card report-card"
        href="/expenditure"
        aria-label="View expenditure report"
      >
        <h2>
          <Activity size={20} strokeWidth={1.5} aria-hidden="true" />Expenditure
          · {period}<ArrowUpRight
            class="open"
            size={18}
            strokeWidth={1.5}
            aria-hidden="true"
          />
        </h2>
        {#if latestExpenditure}<strong
            >{Math.round(latestExpenditure.kcal!)} kcal/day</strong
          >
        {:else}<span
            >{hasExpenditure
              ? 'No estimate in this period.'
              : 'Add a profile and weigh-in to seed expenditure.'}</span
          >{/if}
        {#if expenditureLines.length}
          {@render spark(
            expenditureLines,
            'Inferred expenditure estimate',
            reportColors.expenditure,
            'Energy (kcal/day)',
          )}
          <ProgramStrip
            {programs}
            start={expenditure[0].date}
            end={expenditure.at(-1)!.date}
          />
          <small
            >{expenditure[0].date} – {expenditure.at(-1)?.date} · Bayesian estimate</small
          >
        {/if}
      </a>
      <a
        class="card report-card"
        href="/balance"
        aria-label="View calorie balance report"
      >
        <h2>
          <ArrowLeftRight
            size={20}
            strokeWidth={1.5}
            aria-hidden="true"
          />Calorie balance · {period}<ArrowUpRight
            class="open"
            size={18}
            strokeWidth={1.5}
            aria-hidden="true"
          />
        </h2>
        {#if latestBalance}<strong
            >{Math.round(latestBalance.value!)} kcal/day</strong
          >
        {:else}<span
            >{hasBalance
              ? 'No balance estimate in this period.'
              : 'Log food and weigh-ins to estimate your balance.'}</span
          >{/if}
        {#if balanceLines.length}
          {@render spark(
            balanceLines,
            'Estimated calorie surplus or deficit',
            reportColors.balance,
            'Balance (kcal/day)',
          )}
          <ProgramStrip
            {programs}
            start={expenditure[0].date}
            end={expenditure.at(-1)!.date}
          />
          <small
            >{expenditure[0].date} – {expenditure.at(-1)?.date} · Intake minus expenditure</small
          >
        {/if}
      </a>
      <a class="card report-card" href={`/diary?date=${summary.date}`}>
        <h2>
          <Utensils size={20} strokeWidth={1.5} aria-hidden="true" />Today’s
          intake<ArrowUpRight
            class="open"
            size={18}
            strokeWidth={1.5}
            aria-hidden="true"
          />
        </h2>
        <strong
          >{summary.diary.entry_count
            ? `${Math.round(amount(summary.diary.nutrients, 'energy') ?? 0)} kcal`
            : 'No food logged'}</strong
        >
        <small
          >{summary.diary.entry_count} food entries{summary.target
            ? ` · ${Math.round(summary.target.calories)} kcal target`
            : ''}</small
        >
      </a>
    </div>
  {/if}
</main>
