<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import DeleteProgram from './DeleteProgram.svelte';
  import TimeChart from './charts/TimeChart.svelte';
  import { api, localDay } from '../api';
  import { programLabel } from './programs';
  import { expenditureSeries, balanceSeries } from './report-series';
  import { weightTrendLines } from './weight-trend-lines';
  import { reportColors } from './report-colors';
  import WeightGoalSummary from './WeightGoalSummary.svelte';
  import EditProgramTarget from './EditProgramTarget.svelte';
  import ExpenditureSummary from './ExpenditureSummary.svelte';
  import {
    currentProgramReport,
    type ProgramReport as Report,
  } from './progress-summary';
  import { targetProjection } from './target-projection';
  import type { WeekStart } from '../diary/diary-calendar';
  import type { WeightUnit } from './weigh-ins';
  let { id }: { id?: string } = $props();
  let weekStart = $state<WeekStart>('monday');
  let report = $state<Report | null>(null);
  let error = $state('');
  let sharedWindow = $state<{ start: number; end: number } | null>(null);
  let unit = $state<WeightUnit>('kg');
  const weight = (kg: number) => (unit === 'kg' ? kg : kg * 2.2046226218);
  $effect(() => {
    const programId = id;
    let active = true;
    report = null;
    error = '';
    sharedWindow = null;
    const date = localDay(new Date());
    void (
      programId
        ? api<Report>(`/programs/${encodeURIComponent(programId)}?date=${date}`)
        : currentProgramReport(date)
    )
      .then((result) => {
        if (active) report = result;
      })
      .catch((cause) => {
        if (active)
          error =
            cause instanceof Error ? cause.message : 'Could not load program';
      })
      .finally(() => {
        if (active) loading = false;
      });
    loading = true;
    return () => {
      active = false;
    };
  });
  let loading = $state(true);
  onMount(() => {
    void api<{ weight_unit: WeightUnit; week_start: WeekStart }>('/preferences')
      .then((saved) => {
        unit = saved.weight_unit;
        weekStart = saved.week_start;
      })
      .catch(() => {
        error = 'Could not load reporting preferences';
      });
  });
  let lines = $derived(
    weightTrendLines(
      report?.trend.map((p) => ({ date: p.date, value: weight(p.kg) })) ?? [],
      report?.weigh_ins.map((p) => p.date) ?? [],
    ),
  );
  let weightSeries = $derived([
    {
      label: 'Scale weight',
      color: reportColors.scale,
      background: true,
      markers: true,
      points:
        report?.weigh_ins.map((p) => ({ date: p.date, value: weight(p.kg) })) ??
        [],
    },
    {
      label: 'Weight trend',
      color: reportColors.weight,
      estimate: true,
      points: lines.solid,
    },
    {
      label: 'Weight trend (sparse weigh-ins)',
      hoverLabel: 'Weight trend',
      color: reportColors.weight,
      estimate: true,
      dashed: true,
      points: lines.sparse,
    },
  ]);
  let projection = $derived(report ? targetProjection(report) : null);
  const show = (value: number | null, suffix: string) =>
    value === null ? 'Unknown' : `${Number(value.toFixed(1))} ${suffix}`;
</script>

{#if error}<p role="alert" class="error">{error}</p>{:else if loading}<p>
    Loading program…
  </p>{:else if !report}
  <p>
    Log food or a weigh-in to begin your default maintenance program, or <a
      href="/programs/new">start a new program</a
    >.
  </p>
{:else}
  {@const summary = report.summary}
  <h2>{programLabel(summary)}</h2>
  <DeleteProgram
    id={summary.id}
    label={programLabel(summary)}
    onDeleted={() => goto('/goals?view=programs')}
  />
  <p>
    {summary.started_on} – {summary.ended_on ??
      `ongoing (${summary.report_end})`} · {summary.duration_days} days · {summary.logged_days}
    complete intake days
  </p>
  {#if summary.goal}
    {#key summary.id}
      <EditProgramTarget
        id={summary.id}
        targetKg={summary.goal.target_weight_kg}
        {unit}
        onSaved={(kg) => {
          if (report?.summary.goal) report.summary.goal.target_weight_kg = kg;
        }}
      />
    {/key}
  {/if}
  <WeightGoalSummary {report} {unit} {weekStart} />
  {#if summary.ended_on === null && projection}
    <section class="card" aria-label="Target date projection">
      <h3>Estimated target date</h3>
      <p><strong>{projection.date ?? projection.reason}</strong></p>
      <small
        >Projection of the latest 14 days of trend weight, not the planned goal
        rate. Requires at least eight daily estimates spanning a week and a
        recent trend. This is an estimate, not a guarantee; it will change as
        your trajectory changes.</small
      >
    </section>
  {/if}
  <section class="card" aria-label="Program summary">
    <p>
      Expenditure: <strong
        >{show(summary.starting_expenditure, 'kcal/day')} → {show(
          summary.ending_expenditure,
          'kcal/day',
        )}</strong
      >
      · change {show(summary.expenditure_change, 'kcal/day')}
    </p>
    <small
      >Start/end values are the first and last available estimates inside this
      program. When inference is unavailable, weight uses the causal
      measured-day fallback; missing expenditure remains unknown.</small
    >
    {#if summary.goal}<p>
        Goal: {summary.goal.rate_percent_week === null
          ? `${summary.goal.rate_kg_week} kg/week`
          : `${summary.goal.rate_percent_week}%/week`} · prior {show(
          summary.goal.prior_mean,
          'kcal/day',
        )} ± {show(summary.goal.prior_sd, 'kcal/day')}
      </p>
    {:else}<p>
        Default maintenance program. Its expenditure estimate supplies diary
        targets when no saved targets exist. A profile and weigh-in are needed
        to seed inference.
      </p>{/if}
  </section>
  {#if summary.ended_on === null}<p>
      <a href="/check-in">Weekly check-in</a>
    </p>{/if}
  <section class="card">
    <h2>Weight</h2>
    <TimeChart
      defaultRange="All time"
      series={weightSeries}
      {unit}
      programs={[summary]}
      startDate={summary.started_on}
      endDate={summary.report_end}
      bind:sharedWindow
    />
  </section>
  <section class="card">
    <h2>Expenditure & intake</h2>
    <TimeChart
      defaultRange="All time"
      series={expenditureSeries(report.expenditure)}
      unit="kcal"
      programs={[summary]}
      startDate={summary.started_on}
      endDate={summary.report_end}
      bind:sharedWindow
    />
    <ExpenditureSummary
      points={report.expenditure}
      start={summary.started_on}
      end={summary.report_end}
      {weekStart}
    />
  </section>
  <section class="card">
    <h2>Calorie balance</h2>
    <p>
      The program goal line is the planned surplus or deficit, not a saved
      check-in calorie target. Percentage goals follow daily trend weight;
      missing weights remain unknown.
    </p>
    <TimeChart
      defaultRange="All time"
      series={balanceSeries(report.expenditure, [summary])}
      unit="kcal"
      programs={[summary]}
      startDate={summary.started_on}
      endDate={summary.report_end}
      bind:sharedWindow
    />
  </section>
{/if}
