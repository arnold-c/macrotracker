<script lang="ts">
  import { visiblePrograms, type ProgramSpan } from './programs';
  let {
    programs,
    start,
    end,
  }: { programs: ProgramSpan[]; start: string; end: string } = $props();
  const bars = $derived(visiblePrograms(programs, start, end));
  const time = (date: string) => Date.parse(`${date}T00:00:00Z`);
  const x = (date: string) =>
    (100 * (time(date) - time(start))) /
    Math.max(86400000, time(end) - time(start));
</script>

<svg
  viewBox="0 0 100 5"
  role="img"
  aria-label="Program spans"
  preserveAspectRatio="none"
  style="width:100%;height:8px"
>
  {#each bars as bar}<rect
      x={x(bar.from)}
      y="0"
      width={Math.max(1, x(bar.until) - x(bar.from))}
      height="5"
      fill={bar.color}
    >
      <title>{bar.label}: {bar.started_on} – {bar.ended_on ?? 'ongoing'}</title>
    </rect>{/each}
</svg>
