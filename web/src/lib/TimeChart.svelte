<script lang="ts">
  import { onMount } from 'svelte';
  import { localDay } from '$lib/api';
  type Point = { date: string; value: number | null };
  type Band = { date: string; lower: number | null; upper: number | null };
  type Series = { label: string; color: string; points: Point[]; band?: Band[]; innerBand?: Band[]; background?: boolean; dashed?: boolean; intake?: boolean };
  let { series, unit = '' }: { series: Series[]; unit?: string } = $props();
  const ranges = ['1W', '2W', '1M', '3M', '6M', '1Y', 'All time'] as const;
  type Range = (typeof ranges)[number];
  let range = $state<Range>('3M');
  const rangeStorageKey = 'progress-chart-range';
  const endStorageKey = 'progress-chart-end-date';
  const today = localDay(new Date());
  let selectedEnd = $state(today);
  const validEnd = (date: string) => /^\d{4}-\d{2}-\d{2}$/.test(date) &&
    !Number.isNaN(Date.parse(`${date}T00:00:00Z`)) &&
    new Date(`${date}T00:00:00Z`).toISOString().slice(0, 10) === date && date <= today;
  onMount(() => {
    try {
      const savedRange = localStorage.getItem(rangeStorageKey);
      if (ranges.some(option => option === savedRange)) range = savedRange as Range;
      const savedEnd = localStorage.getItem(endStorageKey);
      if (savedEnd && validEnd(savedEnd)) selectedEnd = savedEnd;
    } catch { /* Private browsing may disable storage. */ }
  });
  function setEnd(date: string) {
    selectedEnd = validEnd(date) ? date : today;
    offset = 0;
    hovered = null;
    try { localStorage.setItem(endStorageKey, selectedEnd); } catch { /* Chart still works without storage. */ }
  }
  function setRange(option: Range) {
    range = option;
    offset = 0;
    hovered = null;
    try { localStorage.setItem(rangeStorageKey, option); } catch { /* Chart still works without storage. */ }
  }
  let hovered = $state<number | null>(null);
  const dayMs = 86400000;
  const days: Record<string, number> = { '1W': 7, '2W': 14, '1M': 30, '3M': 90, '6M': 180, '1Y': 365 };
  let offset = $state(0);
  let available = $derived(series.flatMap(s => s.points.map(p => p.date)).sort());
  let earliest = $derived(available[0] ?? today);
  let endpoint = $derived(selectedEnd < earliest ? earliest : selectedEnd);
  const timestamp = (date: string) => Date.parse(`${date}T00:00:00Z`);
  const format = (time: number) => new Date(time).toISOString().slice(0, 10);
  let duration = $derived(range === 'All time' ? Math.max(1, (timestamp(endpoint) - timestamp(earliest)) / dayMs + 1) : days[range]);
  let maxOffset = $derived(Math.max(0, (timestamp(endpoint) - timestamp(earliest)) / dayMs - duration + 1));
  let windowEnd = $derived(timestamp(endpoint) - Math.min(offset, maxOffset) * dayMs);
  let windowStart = $derived(range === 'All time' ? timestamp(earliest) : windowEnd - (duration - 1) * dayMs);
  let end = $derived(format(windowEnd));
  let start = $derived(format(windowStart));
  let canGoBack = $derived(range !== 'All time' && offset < maxOffset);
  let canGoForward = $derived(offset > 0);
  function navigate(direction: -1 | 1) {
    offset = Math.max(0, Math.min(maxOffset, offset + direction * Math.max(1, Math.floor(duration / 2))));
    hovered = null;
  }
  let drag = $state<{ x: number; offset: number } | null>(null);
  function dragMove(event: PointerEvent) {
    if (!drag) return;
    const rect = event.currentTarget instanceof SVGElement ? event.currentTarget.getBoundingClientRect() : null;
    if (!rect) return;
    offset = Math.max(0, Math.min(maxOffset, drag.offset + (event.clientX - drag.x) / rect.width * duration));
    hovered = null;
  }
  let dates = $derived([...new Set(series.flatMap(s => s.points.map(p => p.date)))].filter(d => d >= start && d <= end).sort());
  let shown = $derived(series.map(s => ({ ...s,
    points: s.points.filter(p => p.date >= start && p.date <= end).sort((a, b) => a.date.localeCompare(b.date)),
    band: s.band?.filter(p => p.date >= start && p.date <= end).sort((a, b) => a.date.localeCompare(b.date)),
    innerBand: s.innerBand?.filter(p => p.date >= start && p.date <= end).sort((a, b) => a.date.localeCompare(b.date))
  })));
  let values = $derived(shown.flatMap(s => [
    ...s.points.flatMap(p => p.value === null ? [] : [p.value]),
    ...(s.band ?? []).flatMap(p => p.lower === null || p.upper === null ? [] : [p.lower, p.upper])
  ]));
  let low = $derived(values.length ? Math.min(...values) : 0);
  let high = $derived(values.length ? Math.max(...values) : 1);
  let pad = $derived(Math.max((high - low) * 0.1, 1));
  let min = $derived(low - pad);
  let max = $derived(high + pad);
  const width = 1440, height = 480, left = 80, right = 30, top = 25, bottom = 55;
  let span = $derived(Math.max(1, (windowEnd - windowStart) / dayMs));
  const x = (date: string) => left + (timestamp(date) - windowStart) / dayMs / span * (width - left - right);
  const y = (value: number) => top + (max - value) / (max - min) * (height - top - bottom);
  function segments(points: Point[]) {
    const result: string[] = [];
    let current: string[] = [];
    for (const p of points) {
      if (p.value === null) { if (current.length) result.push(current.join(' ')); current = []; }
      else current.push(`${x(p.date)},${y(p.value)}`);
    }
    if (current.length) result.push(current.join(' '));
    return result;
  }
  function bandPolygons(band: Band[]) {
    const result: string[] = [];
    let current: Band[] = [];
    const flush = () => {
      if (current.length) result.push([
        ...current.map(p => `${x(p.date)},${y(p.upper!)}`),
        ...current.toReversed().map(p => `${x(p.date)},${y(p.lower!)}`)
      ].join(' '));
      current = [];
    };
    for (const point of band) {
      if (point.lower === null || point.upper === null) flush();
      else current.push(point);
    }
    flush();
    return result;
  }
  function move(event: MouseEvent) {
    const rect = event.currentTarget instanceof SVGElement ? event.currentTarget.getBoundingClientRect() : null;
    if (!rect || !dates.length) return;
    if (drag) return;
    const position = (event.clientX - rect.left) / rect.width * width;
    hovered = dates.reduce((best, date, index) => Math.abs(x(date) - position) < Math.abs(x(dates[best]) - position) ? index : best, 0);
  }
  let ticks = $derived(Array.from({ length: 4 }, (_, i) => format(windowStart + (windowEnd - windowStart) * i / 3)));
  const tickLabel = (date: string) => {
    const day = Number(date.slice(8));
    const suffix = day % 100 >= 11 && day % 100 <= 13 ? 'th' : day % 10 === 1 ? 'st' : day % 10 === 2 ? 'nd' : day % 10 === 3 ? 'rd' : 'th';
    return `${day}${suffix} ${new Date(timestamp(date)).toLocaleString('en', { month: 'short', timeZone: 'UTC' })}`;
  };
  let months = $derived(Array.from({ length: (Number(end.slice(0, 4)) - Number(start.slice(0, 4))) * 12 + Number(end.slice(5, 7)) - Number(start.slice(5, 7)) + 1 }, (_, i) => {
    const first = new Date(Date.UTC(Number(start.slice(0, 4)), Number(start.slice(5, 7)) - 1 + i, 1)).getTime();
    const next = new Date(Date.UTC(Number(start.slice(0, 4)), Number(start.slice(5, 7)) + i, 1)).getTime();
    return { from: Math.max(first, windowStart), until: Math.min(next, windowEnd), alternate: i % 2 === 0 };
  }));
  let years = $derived(Array.from({ length: Number(end.slice(0, 4)) - Number(start.slice(0, 4)) + 1 }, (_, i) => {
    const year = Number(start.slice(0, 4)) + i;
    const from = Math.max(windowStart, timestamp(`${year}-01-01`));
    const until = Math.min(windowEnd, timestamp(`${year + 1}-01-01`));
    return { year, from, until };
  }));
</script>
<div class="time-chart">
  <div class="range-controls" aria-label="Chart date range">{#each ranges as option}<button type="button" class:active={range === option} onclick={() => setRange(option)}>{option}</button>{/each}</div>
  <div class="range-controls"><label>End date <input type="date" min={earliest} max={today} value={selectedEnd} onchange={(event) => setEnd(event.currentTarget.value)} /></label><button type="button" onclick={() => setEnd(today)}>Today</button></div>
  {#if range !== 'All time'}
    <div class="range-controls" aria-label="Navigate chart timeline">
      <button type="button" disabled={!canGoBack} onclick={() => navigate(1)} aria-label="Earlier dates">← Earlier</button>
      <span>{start} – {end}</span>
      <button type="button" disabled={!canGoForward} onclick={() => navigate(-1)} aria-label="Later dates">Later →</button>
    </div>
  {/if}
  {#if dates.length}
    <div class="chart-scroll">
      <svg viewBox={`0 0 ${width} ${height}`} role="img" aria-label="Time series chart; drag horizontally to browse dates" class:dragging={drag !== null} onpointerdown={(event) => { if (range === 'All time') return; event.preventDefault(); drag = { x: event.clientX, offset }; event.currentTarget.setPointerCapture(event.pointerId); }} onpointermove={dragMove} onpointerup={() => drag = null} onpointercancel={() => drag = null} onmousemove={move} onmouseleave={() => hovered = null}>
        {#each months as month}
          {#if month.alternate}<rect x={left + (month.from - windowStart) / dayMs / span * (width - left - right)} y={top} width={(month.until - month.from) / dayMs / span * (width - left - right)} height={height - top - bottom} fill="#f2f5f0" />{/if}
        {/each}
        {#each years as year}
          {#if year.from > windowStart}<line x1={left + (year.from - windowStart) / dayMs / span * (width - left - right)} x2={left + (year.from - windowStart) / dayMs / span * (width - left - right)} y1={top} y2={height - bottom} stroke="#aebca9" stroke-dasharray="3 5" />{/if}
          <text x={left + ((year.from + year.until) / 2 - windowStart) / dayMs / span * (width - left - right)} y={top + 22} text-anchor="middle" font-size="16" font-weight="bold">{year.year}</text>
        {/each}
        {#each [0, 1, 2, 3, 4] as step}
          <line x1={left} x2={width - right} y1={top + step * (height - top - bottom) / 4} y2={top + step * (height - top - bottom) / 4} stroke="#cbd5c8" stroke-dasharray="4 4" />
          <text x={left - 5} y={top + step * (height - top - bottom) / 4 + 4} text-anchor="end" font-size="16">{Math.round(max - step * (max - min) / 4)}</text>
        {/each}
        {#each shown as s}
          {#if s.band}{#each bandPolygons(s.band) as polygon}<polygon points={polygon} fill={s.color} fill-opacity="0.16" />{/each}{/if}
          {#if s.innerBand}{#each bandPolygons(s.innerBand) as polygon}<polygon points={polygon} fill={s.color} fill-opacity="0.28" />{/each}{/if}
          {#each segments(s.points) as segment}<polyline points={segment} fill="none" stroke={s.color} stroke-opacity={s.intake ? 0.5 : s.background ? 0.35 : 1} stroke-width={s.intake && (range === '3M' || range === '6M' || range === '1Y' || range === 'All time') ? 3 : s.background ? 5 : 9} stroke-dasharray={s.dashed ? '12 9' : undefined} />{/each}
          {#if !s.background && !s.dashed && (range === '1W' || range === '2W' || range === '1M')}
            {#each s.points as p}{#if p.value !== null}<circle cx={x(p.date)} cy={y(p.value)} r="7" fill="white" stroke={s.color} stroke-width="3" />{/if}{/each}
          {/if}
        {/each}
        {#each ticks as date}<text x={x(date)} y={height - 8} text-anchor={date === ticks[0] ? 'start' : date === ticks.at(-1) ? 'end' : 'middle'} font-size="16">{tickLabel(date)}</text>{/each}
        {#if hovered !== null}<line x1={x(dates[hovered])} x2={x(dates[hovered])} y1={top} y2={height - bottom} stroke="#333" stroke-dasharray="4 4" />{/if}
      </svg>
    </div>
    {#if hovered !== null}<p class="chart-hover">{dates[hovered]} · {shown.map(s => { const p = s.points.find(p => p.date === dates[hovered ?? 0]); const b = s.band?.find(p => p.date === dates[hovered ?? 0]); const inner = s.innerBand?.find(p => p.date === dates[hovered ?? 0]); return `${s.label}: ${p?.value == null ? '—' : `${p.value.toFixed(1)} ${unit}${inner?.lower != null && inner.upper != null ? ` (50%: ${inner.lower.toFixed(0)}–${inner.upper.toFixed(0)})` : ''}${b?.lower != null && b.upper != null ? ` (80%: ${b.lower.toFixed(0)}–${b.upper.toFixed(0)})` : ''}`}`; }).join(' · ')}</p>{/if}
    <p class="chart-legend">{#each series as s}<span style={`color: ${s.color}`}>● {s.label} </span>{/each}</p>
  {:else}<p>No data in this range.</p>{/if}
</div>
