<script lang="ts">
  import type { WeightChange } from './progress-summary';
  let {
    progress,
    format,
    currentLabel = 'Current',
    showRemaining = false,
    targetKg = null,
  }: {
    progress: WeightChange;
    /** Formats kilograms in the user's unit, optionally with a sign. */
    format: (kg: number | null, signed?: boolean) => string;
    currentLabel?: string;
    /** Program summaries add a row for the distance to the target. */
    showRemaining?: boolean;
    targetKg?: number | null;
  } = $props();
</script>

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
        ><th>{currentLabel}</th><td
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
      {#if showRemaining}
        <tr
          ><th>Remaining to target</th><td
            >{targetKg === null
              ? 'Not specified'
              : format(progress.scale.remaining, true)}</td
          ><td
            >{targetKg === null
              ? 'Not specified'
              : format(progress.trend.remaining, true)}</td
          ></tr
        >
      {/if}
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
