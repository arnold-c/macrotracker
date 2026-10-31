<script lang="ts">
  import { weightChange } from './progress-summary';
  import WeightChangeTable from './WeightChangeTable.svelte';
  import type { DatePeriod } from './charts/chart-ranges';
  import type { WeekStart } from '../diary/diary-calendar';
  import type { TrendPoint } from './weigh-ins';
  let {
    scale,
    trend,
    period,
    format,
    weekStart = 'monday',
  }: {
    scale: TrendPoint[];
    trend: TrendPoint[];
    /** The chart's displayed period; nothing outside it is summarised. */
    period: DatePeriod;
    format: (kg: number | null, signed?: boolean) => string;
    weekStart?: WeekStart;
  } = $props();
  let progress = $derived(weightChange({ scale, trend }, period, weekStart));
</script>

<section class="card" aria-label="Weight change in this period">
  <h3>Weight change · {period.start} – {period.end}</h3>
  <WeightChangeTable {progress} {format} currentLabel="Latest" />
  <small
    >Start/latest values are the first/last available in the displayed chart
    period. Average weekly change compares the first and last complete {weekStart ===
    'sunday'
      ? 'Sunday'
      : 'Monday'}-start weekly mean trend weights in the period, divided by
    elapsed weeks; at least two complete weeks of trend estimates are required.
    Program progress is summarised on <a href="/goals?view=programs"
      >Goals &amp; Programs</a
    >.</small
  >
</section>
