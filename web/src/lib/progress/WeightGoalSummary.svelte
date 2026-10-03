<script lang="ts">
  import { weightProgress, type ProgramReport } from './progress-summary';
  import { programLabel } from './programs';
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
  <div class="weight-table">
    <table>
      <thead><tr><th>Weight</th><th>Scale</th><th>Trend</th></tr></thead>
      <tbody>
        <tr
          ><th>Starting</th><td
            >{format(progress.scale.first?.kg ?? null)}<small
              >{progress.scale.first?.date ?? 'No measurement'}</small
            ></td
          ><td
            >{format(progress.trend.first?.kg ?? null)}<small
              >{progress.trend.first?.date ?? 'No estimate'}</small
            ></td
          ></tr
        >
        <tr
          ><th>{report.summary.ended_on ? 'Final available' : 'Current'}</th><td
            >{format(progress.scale.current?.kg ?? null)}<small
              >{progress.scale.current?.date ?? 'No measurement'}</small
            ></td
          ><td
            >{format(progress.trend.current?.kg ?? null)}<small
              >{progress.trend.current?.date ?? 'No estimate'}</small
            ></td
          ></tr
        >
        <tr
          ><th>Change since start</th><td
            >{format(progress.scale.change, true)}</td
          ><td>{format(progress.trend.change, true)}</td></tr
        >
        <tr
          ><th>Remaining to target</th><td
            >{report.summary.goal?.target_weight_kg == null
              ? 'Not specified'
              : format(progress.scale.remaining, true)}</td
          ><td
            >{report.summary.goal?.target_weight_kg == null
              ? 'Not specified'
              : format(progress.trend.remaining, true)}</td
          ></tr
        >
      </tbody>
    </table>
  </div>
  <p>
    Average trend change per week: <strong
      >{progress.weeklyChange === null
        ? 'Insufficient data'
        : `${format(progress.weeklyChange, true)}/week`}</strong
    >
  </p>
  <small
    >Start/current values are the first/latest available within this program,
    through {report.summary.report_end}. Remaining = target − current (negative
    means weight to lose; positive means weight to gain). Average weekly change
    compares the first and last complete {weekStart === 'sunday'
      ? 'Sunday'
      : 'Monday'}-start weekly mean trend weights, divided by elapsed weeks; at
    least two complete weeks of trend estimates are required. Trend uses the
    causal fallback if inference is unavailable.</small
  >
</section>

<style>
  .weight-table {
    overflow-x: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    text-align: left;
    padding: 0.55rem 0.35rem;
    border-bottom: 1px solid var(--border, #ddd);
  }
  td small {
    display: block;
    font-size: 0.75rem;
  }
</style>
