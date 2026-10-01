<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import DeleteProgram from '$lib/DeleteProgram.svelte';
  import { page } from '$app/state';
  import AppHeader from '$lib/AppHeader.svelte';
  import TimeChart from '$lib/TimeChart.svelte';
  import { api, localDay } from '$lib/api';
  import { programLabel } from '$lib/programs';
  import { expenditureSeries, balanceSeries } from '$lib/report-series';
  import { weightTrendLines } from '$lib/weight-trend-lines';
  import { reportColors } from '$lib/report-colors';
  import WeightGoalSummary from '$lib/WeightGoalSummary.svelte';
  import EditProgramTarget from '$lib/EditProgramTarget.svelte';
  import ExpenditureSummary from '$lib/ExpenditureSummary.svelte';
  import type { ProgramReport as Report } from '$lib/progress-summary';
  import type { WeekStart } from '$lib/diary-calendar';
  let weekStart = $state<WeekStart>('monday');
  let report = $state<Report | null>(null);
  let error = $state('');
  let sharedWindow = $state<{ start: number; end: number } | null>(null);
  let unit = $state<'kg' | 'lb'>('kg');
  const weight = (kg: number) => unit === 'kg' ? kg : kg * 2.2046226218;
  $effect(() => {
    const id = page.params.id;
    let active = true;
    report = null; error = '';
    void api<Report>(`/programs/${encodeURIComponent(id ?? '')}?date=${localDay(new Date())}`)
      .then((result) => { if (active) report = result; }).catch((cause) => { if (active) error = cause.message; });
    return () => { active = false; };
  });
  onMount(() => { void api<{ weight_unit: 'kg' | 'lb'; week_start: WeekStart }>('/preferences').then((saved) => { unit = saved.weight_unit; weekStart = saved.week_start; }).catch(() => { error = 'Could not load reporting preferences'; }); });
  let lines = $derived(weightTrendLines(report?.trend.map(p => ({ date:p.date,value:weight(p.kg) })) ?? [], report?.weigh_ins.map(p => p.date) ?? []));
  let weightSeries = $derived([
    { label:'Scale weight',color:'#607f99',background:true,markers:true,points: report?.weigh_ins.map(p => ({ date:p.date,value:weight(p.kg) })) ?? [] },
    { label:'Weight trend',color:reportColors.weight,points:lines.solid },
    { label:'Weight trend (sparse weigh-ins)',hoverLabel:'Weight trend',color:reportColors.weight,dashed:true,points:lines.sparse }
  ]);
  const show = (value: number | null, suffix: string) => value === null ? 'Unknown' : `${Number(value.toFixed(1))} ${suffix}`;
</script>
<svelte:head><title>Program dashboard · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Program dashboard" />
  <a href="/goals#programs">← Goals & Programs</a> · <a href="/progress">Main progress reports</a>
  {#if error}<p role="alert" class="error">{error}</p>{:else if !report}<p>Loading program…</p>{:else}
    {@const summary = report.summary}
    <h2>{programLabel(summary)}</h2>
    <DeleteProgram id={summary.id} label={programLabel(summary)} onDeleted={() => goto('/goals#programs')} />
    <p>{summary.started_on} – {summary.ended_on ?? `ongoing (${summary.report_end})`} · {summary.duration_days} days · {summary.logged_days} complete intake days</p>
    {#if summary.goal}
      {#key summary.id}
        <EditProgramTarget id={summary.id} targetKg={summary.goal.target_weight_kg} {unit}
          onSaved={(kg) => { if (report?.summary.goal) report.summary.goal.target_weight_kg = kg; }} />
      {/key}
    {/if}
    <WeightGoalSummary {report} {unit} {weekStart} />
    <section class="card" aria-label="Program summary">
      <p>Expenditure: <strong>{show(summary.starting_expenditure,'kcal/day')} → {show(summary.ending_expenditure,'kcal/day')}</strong> · change {show(summary.expenditure_change,'kcal/day')}</p>
      <small>Start/end values are the first and last available estimates inside this program. When inference is unavailable, weight uses the causal measured-day fallback; missing expenditure remains unknown.</small>
      {#if summary.goal}<p>Goal: {summary.goal.rate_percent_week === null ? `${summary.goal.rate_kg_week} kg/week` : `${summary.goal.rate_percent_week}%/week`} · prior {show(summary.goal.prior_mean,'kcal/day')} ± {show(summary.goal.prior_sd,'kcal/day')}</p>
      {:else}<p>Default maintenance program. Its expenditure estimate supplies diary targets when no saved targets exist. A profile and weigh-in are needed to seed inference.</p>{/if}
    </section>
    <section class="card"><h2>Weight</h2><TimeChart series={weightSeries} {unit} programs={[summary]} startDate={summary.started_on} endDate={summary.report_end} bind:sharedWindow /></section>
    <section class="card"><h2>Expenditure & intake</h2><TimeChart series={expenditureSeries(report.expenditure)} unit="kcal" programs={[summary]} startDate={summary.started_on} endDate={summary.report_end} bind:sharedWindow />
      <ExpenditureSummary points={report.expenditure} start={summary.started_on} end={summary.report_end} {weekStart} />
    </section>
    <section class="card"><h2>Calorie balance</h2><TimeChart series={balanceSeries(report.expenditure)} unit="kcal" programs={[summary]} startDate={summary.started_on} endDate={summary.report_end} bind:sharedWindow /></section>
  {/if}
</main>
