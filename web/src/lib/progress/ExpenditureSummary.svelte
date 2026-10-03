<script lang="ts">
  import { expenditureProgress } from './progress-summary';
  import type { ExpenditurePoint } from './report-series';
  import type { WeekStart } from '../diary/diary-calendar';
  let {
    points,
    start,
    end,
    weekStart = 'monday',
  }: {
    points: ExpenditurePoint[];
    start: string;
    end: string;
    weekStart?: WeekStart;
  } = $props();
  let progress = $derived(expenditureProgress(points, start, end, weekStart));
</script>

<section class="card" aria-label="Expenditure summary">
  <p>
    Current expenditure estimate: <strong
      >{progress.latest?.kcal == null
        ? 'Unknown'
        : `${Math.round(progress.latest.kcal)} kcal/day`}</strong
    >
    {#if progress.latest}<small>
        · {progress.latest.date}{progress.latest.updated
          ? ''
          : ' · prior / carried estimate (not updated)'}</small
      >{/if}
  </p>
  <p>
    Weekly expenditure: <strong>{progress.status}</strong
    >{#if progress.percent !== null}
      · {progress.percent > 0 ? '+' : ''}{progress.percent.toFixed(1)}% vs.
      previous week{/if}
  </p>
  {#if progress.percent !== null}
    <p>
      Week of {progress.weeks[0]}: {Math.round(progress.previous!)} kcal/day → week
      of {progress.weeks[1]}: {Math.round(progress.current!)} kcal/day (weekly means).
    </p>
  {/if}
  <small
    >Compares the latest two consecutive completed {weekStart === 'sunday'
      ? 'Sunday'
      : 'Monday'}-start weeks within this program, through {end}. Both require
    an updated expenditure estimate on all seven days. More than +3% is
    increasing, below −3% is decreasing; otherwise flat. Prior-only or carried
    estimates mean insufficient data.</small
  >
</section>
