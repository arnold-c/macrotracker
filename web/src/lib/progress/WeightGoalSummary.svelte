<script lang="ts">
  import { weightProgress, type ProgramReport } from './progress-summary';
  import { programLabel } from './programs';
  import WeightChangeTable from './WeightChangeTable.svelte';
  import type { WeekStart } from '../diary/diary-calendar';
  let {
    report,
    unit = 'kg',
    weekStart = 'monday',
  }: {
    report: ProgramReport;
    unit?: 'kg' | 'lb';
    weekStart?: WeekStart;
  } = $props();
  const format = (kg: number | null, signed = false) => {
    if (kg === null) return 'Unknown';
    const value = kg * (unit === 'lb' ? 2.2046226218 : 1);
    return `${signed && value > 0 ? '+' : ''}${value.toFixed(1)} ${unit}`;
  };
  let progress = $derived(weightProgress(report, weekStart));
</script>

<section class="card" aria-label="Weight goal progress">
  <h3>
    Weight goal progress · <a href={`/programs/${report.summary.id}`}
      >{programLabel(report.summary)}</a
    >
  </h3>
  <p>
    Target weight: <strong
      >{report.summary.goal?.target_weight_kg == null
        ? 'Not specified'
        : format(report.summary.goal.target_weight_kg)}</strong
    >
  </p>
  <WeightChangeTable
    {progress}
    {format}
    currentLabel={report.summary.ended_on ? 'Final available' : 'Current'}
    showRemaining
    targetKg={report.summary.goal?.target_weight_kg ?? null}
  />
  <small
    >Start/current values are the first/latest available within this program,
    {report.summary.started_on} – {report.summary.report_end}. Remaining = target − current (negative
    means weight to lose; positive means weight to gain). Average weekly change
    compares the first and last complete {weekStart === 'sunday'
      ? 'Sunday'
      : 'Monday'}-start weekly mean trend weights, divided by elapsed weeks; at
    least two complete weeks of trend estimates are required. Trend uses the
    causal fallback if inference is unavailable.</small
  >
</section>
