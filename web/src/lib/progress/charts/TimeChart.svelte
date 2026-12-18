<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import {
    initialChartView,
    createChartInteraction,
    type ChartSession,
  } from './chart-interaction.svelte';
  import { acceptsShortcut, chartRanges, todayKey } from '$lib/ui/shortcuts';
  import { arrowDirection } from '$lib/ui/arrow-keys';
  import { axisTicks } from '$lib/progress/charts/chart-axis';
  import { localDay } from '$lib/api';
  import { ArrowRight, CalendarRange } from '@lucide/svelte';
  import { dismissOnOutsidePress } from '$lib/ui/add-menu';
  import DateRangePicker from './DateRangePicker.svelte';
  import { visiblePrograms, type ProgramSpan } from '$lib/progress/programs';
  import { wheelZoomScale } from '$lib/progress/charts/chart-window';
  import { pointRuns, withNeighbours } from '$lib/progress/charts/chart-lines';
  import { periodChanges } from '$lib/progress/charts/chart-change';
  import type {
    DatePeriod,
    PresetRange,
  } from '$lib/progress/charts/chart-ranges';
  import {
    formatValue,
    tooltipRows,
    type TooltipSeries,
  } from '$lib/progress/charts/chart-tooltip';
  const chartId = $props.id();
  const clipId = `time-chart-plot-${chartId}`;
  type Point = { date: string; value: number | null; marker?: boolean };
  type Band = { date: string; lower: number | null; upper: number | null };
  type Series = Omit<TooltipSeries, 'points'> & {
    points: Point[];
    band?: Band[];
    innerBand?: Band[];
    background?: boolean;
    dashed?: boolean;
    intake?: boolean;
    markers?: boolean;
    estimate?: boolean;
  };
  type DateWindow = { start: number; end: number } | null;
  // Bind the same value across charts to link their zoom and navigation.
  let {
    series,
    unit = '',
    programs = [],
    programError = '',
    viewSession,
    defaultRange = '1M',
    startDate,
    endDate,
    sharedWindow = $bindable(),
    visiblePeriod = $bindable(),
  }: {
    series: Series[];
    unit?: string;
    programs?: ProgramSpan[];
    programError?: string;
    viewSession?: ChartSession;
    defaultRange?: Range;
    startDate?: string;
    endDate?: string;
    sharedWindow?: DateWindow;
    /** Output only: the dates currently displayed, for linked summaries. */
    visiblePeriod?: DatePeriod | null;
  } = $props();
  const ranges = chartRanges;
  type Range = PresetRange;
  // Capture caller-owned visit/defaults once, not on subsequent prop updates.
  const session = untrack(() => viewSession);
  const savedView = session?.view;
  const today = localDay(new Date());
  const initialView = untrack(() => initialChartView(today, defaultRange, savedView));
  const available = $derived(
    series.flatMap((s) => s.points.map((p) => p.date)).sort(),
  );
  const interaction = createChartInteraction({
    today, initial: initialView, dates: () => available,
    startDate: () => startDate, endDate: () => endDate,
    linked: () => sharedWindow !== undefined,
  });
  if (sharedWindow !== undefined && savedView)
    sharedWindow = savedView.customWindow;
  const sameWindow = (a: DateWindow | undefined, b: DateWindow) =>
    a?.start === b?.start && a?.end === b?.end;
  $effect(() => {
    const shared = sharedWindow;
    if (shared !== undefined) untrack(() => interaction.syncWindow(shared));
  });
  $effect(() => {
    const local = interaction.customWindow;
    untrack(() => {
      if (sharedWindow !== undefined && !sameWindow(sharedWindow, local))
        sharedWindow = local;
    });
  });
  $effect(() => {
    if (session) session.view = interaction.view;
  });
  const range = $derived(interaction.range);
  let chartElement: HTMLDivElement;
  let width = $state(720);
  let viewportHeight = $state(800);
  let viewportWidth = $state(1200);
  // Phones in landscape: the usual height rule bottoms out at 220px there.
  let shortLandscape = $derived(
    viewportHeight < 600 && viewportWidth > viewportHeight,
  );
  let compact = $derived(width < 600);
  // Compact charts drop the y axis (values sit inside the plot) and grow
  // taller so the full-width plot stays readable on phones.
  let height = $derived(
    compact
      ? Math.min(
          520,
          Math.max(360, Math.min(width * 1.25, viewportHeight * 0.7)),
        )
      : shortLandscape
        ? Math.max(330, Math.min(370, viewportHeight * 0.9))
        : Math.min(
            440,
            Math.max(220, Math.min(width * 0.7, viewportHeight * 0.48)),
          ),
  );
  // About a character of gutter on phones so edge date labels are not flush.
  let left = $derived(compact ? 10 : 72);
  let right = $derived(compact ? 10 : 24);
  let top = $derived(compact ? 20 : 25);
  let fontSize = $derived(compact ? 11 : 14);
  const selectedEnd = $derived(interaction.selectedEnd);
  onMount(() => {
    const observer = new ResizeObserver(() => {
      width = chartElement.clientWidth;
    });
    observer.observe(chartElement);
    width = chartElement.clientWidth;
    const resize = () => {
      viewportHeight = window.innerHeight;
      viewportWidth = window.innerWidth;
    };
    resize();
    window.addEventListener('resize', resize);
    // Program charts open across their full history; reports share this visit's view.
    interaction.mount();
    return () => {
      interaction.cancel();
      observer.disconnect();
      window.removeEventListener('resize', resize);
    };
  });
  let datePicker: HTMLDetailsElement;
  let pickerOpen = $state(false);
  /** The newest date a chart can end on: the program end or today. */
  const latest = $derived(endDate ?? today);
  const setEnd = interaction.setEnd;
  const setRange = interaction.setRange;
  const navigate = interaction.navigate;
  const hovered = $derived(interaction.hovered);
  const hoverY = $derived(interaction.hoverY);
  const dragging = $derived(interaction.dragging);
  const dayMs = 86400000;
  const timestamp = (date: string) => Date.parse(`${date}T00:00:00Z`);
  const format = (time: number) => new Date(time).toISOString().slice(0, 10);
  const duration = $derived(interaction.duration);
  const earliest = $derived(interaction.earliest);
  const windowStart = $derived(interaction.windowStart);
  const windowEnd = $derived(interaction.windowEnd);
  const end = $derived(format(windowEnd));
  const start = $derived(format(windowStart));
  const spans = $derived(visiblePrograms(programs, start, end));
  $effect(() => {
    const period = { start, end };
    untrack(() => {
      if (visiblePeriod?.start !== start || visiblePeriod?.end !== end)
        visiblePeriod = period;
    });
  });
  const bottom = $derived(spans.length ? (compact ? 82 : 92) : compact ? 54 : 60);
  const canGoBack = $derived(interaction.canGoBack);
  const canGoForward = $derived(interaction.canGoForward);
  function arrowKey(event: KeyboardEvent) {
    if (acceptsShortcut(event)) {
      const preset = chartRanges[Number(event.key) - 1];
      if (preset || event.key.toUpperCase() === todayKey) {
        // Linked macro charts all receive the same command.
        if (preset) setRange(preset);
        else setEnd(endDate ?? localDay(new Date()), true);
        event.preventDefault();
        return;
      }
    }
    const direction = arrowDirection(event);
    if (!direction || !dates.length) return;
    // Left shows earlier dates, right shows later dates.
    if (direction < 0 ? !canGoBack : !canGoForward) return;
    event.preventDefault();
    navigate(direction < 0 ? 1 : -1);
  }
  function pointerDown(event: PointerEvent) {
    if (event.pointerType === 'mouse' && event.button !== 0) return;
    if (!(event.currentTarget instanceof SVGElement)) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    interaction.pointerDown(event.pointerId, event.clientX);
    // Mice already inspect on hover, so only touch and pen use long-press.
    if (event.pointerType !== 'mouse') startLongPress(event);
  }
  // A held press (without moving) switches from panning to inspecting:
  // the hover line and tooltip then follow the pointer until release.
  const longPressMs = 450;
  const longPressSlop = 8;
  let longPress: {
    id: number; x: number; y: number; timer: ReturnType<typeof setTimeout>;
    target: SVGElement; active: boolean;
  } | null = null;
  function endLongPress() {
    if (longPress) clearTimeout(longPress.timer);
    longPress = null;
  }
  function startLongPress(event: PointerEvent) {
    endLongPress();
    if (!(event.currentTarget instanceof SVGElement)) return;
    const target = event.currentTarget;
    const id = event.pointerId;
    const timer = setTimeout(() => {
      if (!longPress || longPress.id !== id) return;
      longPress.active = true;
      interaction.pointerUp(id);
      inspect(longPress.target, longPress.x, longPress.y);
    }, longPressMs);
    longPress = { id, x: event.clientX, y: event.clientY, timer, target, active: false };
  }
  function pointerMove(event: PointerEvent) {
    if (longPress?.id === event.pointerId) {
      if (longPress.active) {
        longPress.x = event.clientX;
        longPress.y = event.clientY;
        inspect(longPress.target, event.clientX, event.clientY);
        return;
      }
      if (Math.hypot(event.clientX - longPress.x, event.clientY - longPress.y) > longPressSlop) {
        endLongPress();
      }
    }
    if (!interaction.hasPointer(event.pointerId) ||
        !(event.currentTarget instanceof SVGElement)) return;
    interaction.pointerMove(
      event.pointerId, event.clientX,
      event.currentTarget.getBoundingClientRect().width,
    );
  }
  function pointerUp(event: PointerEvent) {
    if (longPress?.id === event.pointerId) {
      const wasInspecting = longPress.active;
      endLongPress();
      if (wasInspecting) interaction.clearHover();
    }
    interaction.pointerUp(event.pointerId);
  }
  function wheel(event: WheelEvent) {
    if (dragging || !event.deltaY) return;
    const rect = event.currentTarget instanceof SVGElement
      ? event.currentTarget.getBoundingClientRect() : null;
    if (!rect?.width) return;
    event.preventDefault();
    const plotX = ((event.clientX - rect.left) / rect.width) * width;
    const anchor = (plotX - left) / (width - left - right);
    interaction.zoom(wheelZoomScale(event.deltaY, event.deltaMode), anchor);
  }
  let dates = $derived(
    [...new Set(series.flatMap((s) => s.points.map((p) => p.date)))]
      .filter((d) => d >= start && d <= end)
      .sort(),
  );
  // Drawn series extend one point past each edge (clipped) so lines do not
  // stop short of the plot edge; the y scale uses only in-window values.
  let shown = $derived(
    series.map((s) => ({
      ...s,
      points: withNeighbours(s.points, start, end),
      band: s.band && withNeighbours(s.band, start, end),
      innerBand: s.innerBand && withNeighbours(s.innerBand, start, end),
    })),
  );
  const inWindow = (p: { date: string }) => p.date >= start && p.date <= end;
  let changes = $derived(periodChanges(series, start, end));
  let values = $derived(
    shown.flatMap((s) => [
      ...s.points
        .filter(inWindow)
        .flatMap((p) => (p.value === null ? [] : [p.value])),
      ...(s.band ?? [])
        .filter(inWindow)
        .flatMap((p) =>
          p.lower === null || p.upper === null ? [] : [p.lower, p.upper],
        ),
      ...(s.innerBand ?? [])
        .filter(inWindow)
        .flatMap((p) =>
          p.lower === null || p.upper === null ? [] : [p.lower, p.upper],
        ),
    ]),
  );
  let allValues = $derived(
    series.flatMap((s) => [
      ...s.points.flatMap((p) => (p.value === null ? [] : [p.value])),
      ...(s.band ?? []).flatMap((p) =>
        p.lower === null || p.upper === null ? [] : [p.lower, p.upper],
      ),
      ...(s.innerBand ?? []).flatMap((p) =>
        p.lower === null || p.upper === null ? [] : [p.lower, p.upper],
      ),
    ]),
  );
  const fixedAxis = $derived(interaction.fixedAxis);
  let axisValues = $derived(fixedAxis ? allValues : values);
  let low = $derived(axisValues.length ? Math.min(...axisValues) : 0);
  let high = $derived(axisValues.length ? Math.max(...axisValues) : 1);
  let pad = $derived(Math.max((high - low) * 0.1, 1));
  let min = $derived(low - pad);
  let max = $derived(high + pad);
  let verticalTicks = $derived(axisTicks(min, max, compact));
  const inlineValueLabel = (value: number, index: number) =>
    `${Math.round(value)}${index === 0 && unit ? ` ${unit}` : ''}`;
  let axisButtonXAdjustment = $derived(
    compact
      ? Math.max(
          47,
          ...verticalTicks.map(
            (value, index) => 15 + inlineValueLabel(value, index).length * 6.4,
          ),
        )
      : 20,
  );
  let axisButtonX = $derived(left + axisButtonXAdjustment);
  let axisButtonY = $derived(Math.max(16, top - 34));
  let span = $derived(Math.max(1, (windowEnd - windowStart) / dayMs));
  const x = (date: string) =>
    left +
    ((timestamp(date) - windowStart) / dayMs / span) * (width - left - right);
  const y = (value: number) =>
    top + ((max - value) / (max - min)) * (height - top - bottom);
  const polyline = (run: { date: string; value: number }[]) =>
    run.map((p) => `${x(p.date)},${y(p.value)}`).join(' ');
  // Zoomed in, every point of a primary line is marked; points that cannot
  // form a line are always marked so they never disappear.
  const stroke = (s: Series) => ({
    opacity: s.intake ? 0.5 : s.background ? 0.35 : 1,
    width:
      s.intake && duration >= 90
        ? compact
          ? 1
          : 2
        : s.background
          ? compact
            ? 1.5
            : 2.5
          : compact
            ? 2
            : 3.5,
    dash: s.dashed ? '5 4' : undefined,
  });
  const markedWhenZoomed = (s: Series) =>
    (s.markers || !s.background) && !s.dashed;
  function markerPoints(s: Series) {
    const all = duration <= 30 && markedWhenZoomed(s);
    const isolated = new Set<Point>(pointRuns(s.points).isolated);
    return s.points.filter(
      (p): p is Point & { value: number } =>
        p.value !== null &&
        p.marker !== false &&
        inWindow(p) &&
        (all || isolated.has(p)),
    );
  }
  function bandPolygons(band: Band[]) {
    const result: string[] = [];
    let current: Band[] = [];
    const flush = () => {
      if (current.length)
        result.push(
          [
            ...current.map((p) => `${x(p.date)},${y(p.upper!)}`),
            ...current.toReversed().map((p) => `${x(p.date)},${y(p.lower!)}`),
          ].join(' '),
        );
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
    if (dragging || !(event.currentTarget instanceof SVGElement)) return;
    inspect(event.currentTarget, event.clientX, event.clientY);
  }
  function inspect(target: SVGElement, clientX: number, clientY: number) {
    const rect = target.getBoundingClientRect();
    if (!dates.length || !rect.width) return;
    const position = ((clientX - rect.left) / rect.width) * width;
    const nextHoverY = Math.max(
      top,
      Math.min(
        height - bottom,
        ((clientY - rect.top) / rect.height) * height,
      ),
    );
    const nextHovered = dates.reduce(
      (best, date, index) =>
        Math.abs(x(date) - position) < Math.abs(x(dates[best]) - position)
          ? index
          : best,
      0,
    );
    interaction.hover(nextHovered, nextHoverY);
  }
  let ticks = $derived(
    Array.from({ length: windowStart === windowEnd ? 1 : 4 }, (_, i) =>
      format(windowStart + ((windowEnd - windowStart) * i) / 3),
    ),
  );
  const tickLabel = (date: string) => {
    const day = Number(date.slice(8));
    const suffix =
      day % 100 >= 11 && day % 100 <= 13
        ? 'th'
        : day % 10 === 1
          ? 'st'
          : day % 10 === 2
            ? 'nd'
            : day % 10 === 3
              ? 'rd'
              : 'th';
    return `${day}${suffix} ${new Date(timestamp(date)).toLocaleString('en', { month: 'short', timeZone: 'UTC' })}`;
  };
  const dayLabel = (date: string) => `${tickLabel(date)} ${date.slice(0, 4)}`;
  let months = $derived(
    Array.from(
      {
        length:
          (Number(end.slice(0, 4)) - Number(start.slice(0, 4))) * 12 +
          Number(end.slice(5, 7)) -
          Number(start.slice(5, 7)) +
          1,
      },
      (_, i) => {
        const first = new Date(
          Date.UTC(
            Number(start.slice(0, 4)),
            Number(start.slice(5, 7)) - 1 + i,
            1,
          ),
        ).getTime();
        const next = new Date(
          Date.UTC(Number(start.slice(0, 4)), Number(start.slice(5, 7)) + i, 1),
        ).getTime();
        return {
          from: Math.max(first, windowStart),
          until: Math.min(next, windowEnd),
          alternate: i % 2 === 0,
        };
      },
    ),
  );
  let years = $derived(
    Array.from(
      { length: Number(end.slice(0, 4)) - Number(start.slice(0, 4)) + 1 },
      (_, i) => {
        const year = Number(start.slice(0, 4)) + i;
        const from = Math.max(windowStart, timestamp(`${year}-01-01`));
        const until = Math.min(windowEnd, timestamp(`${year + 1}-01-01`));
        return { year, from, until };
      },
    ),
  );
</script>

<svelte:window onkeydown={arrowKey} />
<svelte:document
  onpointerdown={(event) => dismissOnOutsidePress(datePicker, event.target)}
/>
<div class="time-chart" bind:this={chartElement}>
  <!-- One line on every screen: presets, then the date picker and Today. -->
  <div class="chart-toolbar">
    <div class="range-presets" role="group" aria-label="Chart date range">
      {#each ranges as option}<button
          type="button"
          class:active={range === option}
          aria-pressed={range === option}
          onclick={() => setRange(option)}>{option}</button
        >{/each}
    </div>
    <div class="chart-toolbar-actions">
      <details
        class="date-picker"
        bind:this={datePicker}
        ontoggle={(event) => (pickerOpen = event.currentTarget.open)}
      >
        <summary
          class="icon-button"
          class:active={range === 'Custom'}
          aria-label={`Choose start and end dates (showing ${start} to ${end})`}
          title="Choose start and end dates"
          ><CalendarRange size={18} strokeWidth={1.75} aria-hidden="true" /></summary
        >
        <!-- Rendered only while open, so it reopens on the chart's dates.
             It stays open after a change so either end can be adjusted. -->
        {#if pickerOpen}
          <div class="date-picker-panel">
            <DateRangePicker
              start={start < earliest ? earliest : start}
              {end}
              min={earliest}
              max={latest}
              onSelect={(from, to) => interaction.setPeriod(from, to)}
              onDone={() => (datePicker.open = false)}
            />
          </div>
        {/if}
      </details>
      <button
        type="button"
        class="today-button"
        disabled={end >= latest}
        title={end >= latest
          ? `Already showing ${endDate ? 'the program end' : 'today'}`
          : undefined}
        onclick={() => setEnd(latest, true)}
        >{endDate ? 'Program end' : 'Today'}<ArrowRight
          size={16}
          strokeWidth={2}
          aria-hidden="true"
        /></button
      >
    </div>
  </div>
  {#if range !== 'All time'}
    <!-- Desktop only: phones browse by dragging the chart. -->
    <div class="range-controls chart-step" aria-label="Navigate chart timeline">
      <button
        type="button"
        disabled={!canGoBack}
        onclick={() => navigate(1)}
        aria-label="Earlier dates">← Earlier</button
      >
      <button
        type="button"
        disabled={!canGoForward}
        onclick={() => navigate(-1)}
        aria-label="Later dates">Later →</button
      >
    </div>
  {/if}
  {#if dates.length}
    <div class="chart-scroll">
      <svg
        viewBox={`0 0 ${width} ${height}`}
        role="img"
        aria-label="Time series chart; drag to browse dates, pinch or scroll to zoom"
        class:dragging
        onwheel={wheel}
        onpointerdown={pointerDown}
        onpointermove={pointerMove}
        onpointerup={pointerUp}
        onpointercancel={pointerUp}
        oncontextmenu={(event) => { if (longPress) event.preventDefault(); }}
        onmousemove={move}
        onmouseleave={() => interaction.clearHover()}
      >
        {#each months as month}
          {#if month.alternate}<rect
              x={left +
                ((month.from - windowStart) / dayMs / span) *
                  (width - left - right)}
              y={top}
              width={((month.until - month.from) / dayMs / span) *
                (width - left - right)}
              height={height - top - bottom}
              class="chart-month-band"
            />{/if}
        {/each}
        {#each years as year}
          {#if year.from > windowStart}<line
              x1={left +
                ((year.from - windowStart) / dayMs / span) *
                  (width - left - right)}
              x2={left +
                ((year.from - windowStart) / dayMs / span) *
                  (width - left - right)}
              y1={top}
              y2={height - bottom}
              class="chart-year-line"
              stroke-dasharray="3 5"
            />{/if}
          {#if ((year.until - year.from) / dayMs / span) * (width - left - right) > 50}<text
              x={left +
                (((year.from + year.until) / 2 - windowStart) / dayMs / span) *
                  (width - left - right)}
              y={top + 18}
              text-anchor="middle"
              font-size={fontSize}
              class="chart-year-label"
              font-weight="bold">{year.year}</text
            >{/if}
        {/each}
        {#each verticalTicks as value}
          <line
            x1={left}
            x2={width - right}
            y1={y(value)}
            y2={y(value)}
            class="chart-grid-line"
            stroke-dasharray="4 4"
          />
          {#if !compact}<text
              x={left - 5}
              y={y(value) + 4}
              text-anchor="end"
              font-size={fontSize}>{Math.round(value)}</text
            >{/if}
        {/each}
        <defs>
          <clipPath id={clipId}
            ><rect
              x={left}
              y={top}
              width={Math.max(0, width - left - right)}
              height={Math.max(0, height - top - bottom)}
            /></clipPath
          >
          <marker
            id="axis-arrow"
            viewBox="0 0 10 10"
            refX="9"
            refY="5"
            markerWidth="7"
            markerHeight="7"
            orient="auto-start-reverse"
            ><path class="chart-axis-arrow" d="M0 0L10 5L0 10z" /></marker
          >
        </defs>
        {#if compact}
          <line
            x1={left}
            x2={width - right}
            y1={height - bottom}
            y2={height - bottom}
            class="chart-axis-line"
            stroke-width="1.25"
          />
        {:else}
          <line
            x1={left}
            x2={left}
            y1={height - bottom}
            y2={Math.max(6, top - 14)}
            class="chart-axis-line"
            stroke-width="1.25"
            marker-end="url(#axis-arrow)"
          />
          <line
            x1={left}
            x2={width - 3}
            y1={height - bottom}
            y2={height - bottom}
            class="chart-axis-line"
            stroke-width="1.25"
            marker-end="url(#axis-arrow)"
          />
          <text
            class="axis-title"
            transform={`translate(12 ${top + (height - top - bottom) / 2}) rotate(-90)`}
            text-anchor="middle"
            font-size={fontSize}
            >{series.length === 1 ? series[0].label : 'Value'}{unit
              ? ` (${unit})`
              : ''}</text
          >
        {/if}
        <g
          class="axis-scale-toggle"
          role="button"
          tabindex="0"
          aria-label={fixedAxis
            ? 'Use flexible vertical axis bounds'
            : 'Use full-series vertical axis bounds'}
          aria-pressed={fixedAxis}
          onpointerdown={(event) => event.stopPropagation()}
          onclick={() => interaction.toggleAxis()}
          onkeydown={(event) => {
            if (event.key === 'Enter' || event.key === ' ') {
              event.preventDefault();
              interaction.toggleAxis();
            }
          }}
        >
          <title
            >{fixedAxis
              ? 'Switch to flexible vertical axis bounds'
              : 'Switch to full-series vertical axis bounds'}</title
          >
          <circle
            cx={axisButtonX}
            cy={axisButtonY}
            r="11"
            stroke-width="1.25"
          />
          {#if fixedAxis}
            <path
              d={`M${axisButtonX} ${axisButtonY - 6}v4m0 0-2-2m2 2 2-2M${axisButtonX} ${axisButtonY + 6}v-4m0 0-2 2m2-2 2 2`}
              fill="none"
              stroke-width="1.4"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          {:else}
            <path
              d={`M${axisButtonX} ${axisButtonY - 1}v-5m0 0-2 2m2-2 2 2M${axisButtonX} ${axisButtonY + 1}v5m0 0-2-2m2 2 2-2`}
              fill="none"
              stroke-width="1.4"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          {/if}
        </g>
        <text
          class="axis-title"
          x={left + (width - left - right) / 2}
          y={height - bottom + 36}
          text-anchor="middle"
          font-size={fontSize}>Date</text
        >
        <g clip-path={`url(#${clipId})`}>
          {#each shown as s}
            {#if s.band}{#each bandPolygons(s.band) as polygon}<polygon
                  points={polygon}
                  style:fill={s.color}
                  fill-opacity="0.16"
                />{/each}{/if}
            {#if s.innerBand}{#each bandPolygons(s.innerBand) as polygon}<polygon
                  points={polygon}
                  style:fill={s.color}
                  fill-opacity="0.28"
                />{/each}{/if}
            {@const line = stroke(s)}
            {#each pointRuns(s.points).lines as run}<polyline
                points={polyline(run)}
                fill="none"
                style:stroke={s.color}
                stroke-opacity={line.opacity}
                stroke-width={line.width}
                stroke-dasharray={line.dash}
              />{/each}
          {/each}
        </g>
        {#if min <= 0 && max >= 0}
          <!-- Keep the reference visible above credible-interval shading. -->
          <line
            class="zero-reference"
            x1={left}
            x2={width - right}
            y1={y(0)}
            y2={y(0)}
            stroke-width="1.5"
          />
        {/if}
        <!-- Markers are unclipped so edge points stay whole; only in-window ones are drawn. -->
        {#each shown as s}
          {#each markerPoints(s) as p}<circle
              cx={x(p.date)}
              cy={y(p.value)}
              r={compact ? 2.5 : 4}
              class="chart-marker"
              style:stroke={s.color}
              stroke-width={compact ? 1.2 : 2}
            />{/each}
        {/each}
        {#if compact}
          <!-- No y axis on phones: gridline values sit on the plot, above the data. -->
          {#each verticalTicks as value, index}<text
              class="inline-value"
              x={left + 4}
              y={y(value) - 4}
              font-size={fontSize}>{inlineValueLabel(value, index)}</text
            >{/each}
        {/if}
        {#each spans as program}
          <a
            href={`/programs/${encodeURIComponent(program.id)}`}
            aria-label={`${program.label}: ${program.started_on} to ${program.ended_on ?? 'ongoing'}`}
          >
            <rect
              x={x(program.from)}
              y={height - 22}
              width={Math.max(3, x(program.until) - x(program.from))}
              height="10"
              rx="2"
              fill={program.color}
            >
              <title
                >{program.label}: {program.started_on} – {program.ended_on ??
                  `ongoing (${program.report_end})`}</title
              >
            </rect>
            <line
              x1={x(program.from)}
              x2={x(program.from)}
              y1={height - 26}
              y2={height - 8}
              stroke={program.color}
            />
            <line
              x1={x(program.until)}
              x2={x(program.until)}
              y1={height - 26}
              y2={height - 8}
              stroke={program.color}
            />
          </a>
        {/each}
        {#each ticks as date}<text
            x={x(date)}
            y={height - bottom + 18}
            text-anchor={date === ticks[0]
              ? 'start'
              : date === ticks.at(-1)
                ? 'end'
                : 'middle'}
            font-size={fontSize}>{tickLabel(date)}</text
          >{/each}
        {#if hovered !== null}<line
            x1={x(dates[hovered])}
            x2={x(dates[hovered])}
            y1={top}
            y2={height - bottom}
            class="chart-hover-line"
            stroke-dasharray="4 4"
          />{/if}
      </svg>
      {#if hovered !== null}
        {@const date = dates[hovered]}
        {@const hoverX = x(date)}
        <!-- Sits beside the hover line, flipping sides so it stays inside the plot. -->
        <div
          class="chart-tooltip"
          role="status"
          style:left={`${(hoverX / width) * 100}%`}
          style:top={`${(hoverY / height) * 100}%`}
          style:transform={`translate(${hoverX > left + (width - left - right) / 2 ? 'calc(-100% - 12px)' : '12px'}, ${hoverY > top + (height - top - bottom) / 2 ? '-100%' : '0'})`}
        >
          <strong>{tickLabel(date)} {date.slice(0, 4)}</strong>
          {#each tooltipRows(shown, date) as row}
            <div class="tooltip-row">
              <span class="tooltip-key" style:background={row.color}
              ></span>{row.label}:
              <strong
                >{row.value === null
                  ? '—'
                  : formatValue(row.value, unit, row.signed)}</strong
              >
            </div>
          {/each}
        </div>
      {/if}
    </div>
    {#if changes.length}<ul class="chart-legend" aria-label="Change over this period">
        {#each changes as change}<li>
            <span class="tooltip-key" style:background={change.color}></span
            >{change.label} change: <strong
              >{formatValue(change.change, unit, true)}</strong
            >
            <small
              >({dayLabel(change.from.date)} → {dayLabel(
                change.to.date,
              )})</small
            >
          </li>{/each}
      </ul>{/if}
    {#if spans.length}<div class="chart-legend" aria-label="Program spans">
        {#each spans as program}<a
            href={`/programs/${encodeURIComponent(program.id)}`}
            style:color={program.color}
            >━ {program.label}: {program.started_on} – {program.ended_on ??
              'ongoing'}</a
          >{/each}
      </div>{/if}
    <ul class="chart-legend" aria-label="Chart legend">
      {#each series as s}
        {@const line = stroke(s)}
        <li>
          <svg class="legend-swatch" viewBox="0 0 32 14" aria-hidden="true">
            {#if s.band}<rect
                x="0"
                y="1"
                width="32"
                height="12"
                style:fill={s.color}
                fill-opacity="0.22"
              />{/if}
            <line
              x1="1"
              x2="31"
              y1="7"
              y2="7"
              style:stroke={s.color}
              stroke-opacity={line.opacity}
              stroke-width={Math.min(line.width, 3)}
              stroke-dasharray={line.dash}
            />
            {#if duration <= 30 && markedWhenZoomed(s)}<circle
                cx="16"
                cy="7"
                r="3.5"
                class="chart-marker"
                style:stroke={s.color}
                stroke-width="1.5"
              />{/if}
          </svg>
          {s.label}
        </li>
      {/each}
    </ul>
  {:else}<p>No data in this range.</p>{/if}
  {#if programError}<small>{programError}</small>{/if}
</div>
