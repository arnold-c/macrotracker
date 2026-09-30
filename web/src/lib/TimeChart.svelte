<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { arrowDirection } from "$lib/arrow-keys";
  import { api, localDay } from "$lib/api";
  import { visiblePrograms, type ProgramSpan } from "$lib/programs";
  let loadedPrograms = $state<ProgramSpan[]>([]);
  let programError = $state("");
  import {
    resizeWindow,
    shiftWindow,
    wheelZoomScale,
    zoomWindow,
  } from "$lib/chart-window";
  import { pointRuns, withNeighbours } from "$lib/chart-lines";
  import {
    formatValue,
    tooltipRows,
    type TooltipSeries,
  } from "$lib/chart-tooltip";
  const chartId = $props.id();
  const clipId = `time-chart-plot-${chartId}`;
  type Point = { date: string; value: number | null; marker?: boolean };
  type Band = { date: string; lower: number | null; upper: number | null };
  type Series = Omit<TooltipSeries, "points"> & {
    points: Point[];
    band?: Band[];
    innerBand?: Band[];
    background?: boolean;
    dashed?: boolean;
    intake?: boolean;
    markers?: boolean;
  };
  type DateWindow = { start: number; end: number } | null;
  // Bind the same value across charts to link their zoom and navigation.
  let {
    series,
    unit = "",
    programs,
    startDate,
    endDate,
    sharedWindow = $bindable(),
  }: {
    series: Series[];
    unit?: string;
    programs?: ProgramSpan[];
    startDate?: string;
    endDate?: string;
    sharedWindow?: DateWindow;
  } = $props();
  const ranges = ["1W", "2W", "1M", "3M", "6M", "1Y", "All time"] as const;
  type Range = (typeof ranges)[number];
  let range = $state<Range | "Custom">("3M");
  let customWindow = $state<DateWindow>(null);
  const sameWindow = (a: DateWindow | undefined, b: DateWindow) =>
    a?.start === b?.start && a?.end === b?.end;
  $effect(() => {
    const shared = sharedWindow;
    if (shared === undefined) return;
    untrack(() => {
      if (sameWindow(shared, customWindow)) return;
      customWindow = shared;
      if (shared) range = "Custom";
      else if (range === "Custom") range = "All time";
      hovered = null;
    });
  });
  $effect(() => {
    const local = customWindow;
    untrack(() => {
      if (sharedWindow !== undefined && !sameWindow(sharedWindow, local))
        sharedWindow = local;
    });
  });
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
  const rangeStorageKey = "progress-chart-range";
  const endStorageKey = "progress-chart-end-date";
  const customStorageKey = "progress-chart-custom-window";
  const today = localDay(new Date());
  let selectedEnd = $state(today);
  const validEnd = (date: string) =>
    /^\d{4}-\d{2}-\d{2}$/.test(date) &&
    !Number.isNaN(Date.parse(`${date}T00:00:00Z`)) &&
    new Date(`${date}T00:00:00Z`).toISOString().slice(0, 10) === date &&
    date <= today;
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
    window.addEventListener("resize", resize);
    if (!programs)
      void api<ProgramSpan[]>(`/programs?date=${today}`)
        .then((result) => (loadedPrograms = result))
        .catch(() => (programError = "Program spans unavailable"));
    if (endDate) {
      selectedEnd = endDate;
      range = "All time";
    }
    try {
      const savedRange = endDate ? null : localStorage.getItem(rangeStorageKey);
      if (ranges.some((option) => option === savedRange))
        range = savedRange as Range;
      const savedEnd = endDate ? null : localStorage.getItem(endStorageKey);
      if (savedEnd && validEnd(savedEnd)) selectedEnd = savedEnd;
      if (
        savedRange === "Custom" ||
        ranges.some((option) => option === savedRange)
      ) {
        const saved = JSON.parse(
          localStorage.getItem(customStorageKey) ?? "null",
        );
        if (
          saved &&
          typeof saved.start === "string" &&
          typeof saved.end === "string" &&
          validEnd(saved.start) &&
          validEnd(saved.end) &&
          saved.start >= earliest &&
          saved.start < saved.end &&
          saved.end <= selectedEnd
        ) {
          customWindow = {
            start: timestamp(saved.start),
            end: timestamp(saved.end),
          };
          range = savedRange === "Custom" ? "Custom" : (savedRange as Range);
        }
      }
    } catch {
      /* Private browsing may disable storage. */
    }
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", resize);
    };
  });
  function saveCustomWindow(savedRange: Range | "Custom" = "Custom") {
    if (!customWindow) return;
    try {
      if (endDate) return;
      localStorage.setItem(rangeStorageKey, savedRange);
      localStorage.setItem(
        customStorageKey,
        JSON.stringify({
          start: format(customWindow.start),
          end: format(customWindow.end),
        }),
      );
    } catch {
      /* Chart still works without storage. */
    }
  }
  function setEnd(date: string, preserveWindow = false) {
    const previousWindow = { start: windowStart, end: windowEnd };
    selectedEnd = validEnd(date)
      ? endDate && date > endDate
        ? endDate
        : date
      : (endDate ?? today);
    offset = 0;
    if (preserveWindow) {
      customWindow = shiftWindow(
        previousWindow.start,
        previousWindow.end,
        timestamp(selectedEnd) - previousWindow.end,
        timestamp(earliest),
        timestamp(selectedEnd),
      );
    } else if (customWindow)
      customWindow = {
        start: Math.max(
          timestamp(earliest),
          Math.min(customWindow.start, timestamp(selectedEnd) - dayMs),
        ),
        end: timestamp(selectedEnd),
      };
    hovered = null;
    try {
      if (!endDate) localStorage.setItem(endStorageKey, selectedEnd);
    } catch {
      /* Chart still works without storage. */
    }
    saveCustomWindow();
  }
  function setRange(option: Range) {
    const resized =
      option === "All time"
        ? null
        : resizeWindow(
            windowStart / dayMs,
            windowEnd / dayMs,
            days[option],
            timestamp(earliest) / dayMs,
            timestamp(endpoint) / dayMs,
          );
    range = option;
    customWindow = resized
      ? { start: resized.start * dayMs, end: resized.end * dayMs }
      : null;
    offset = 0;
    hovered = null;
    try {
      if (!endDate) {
        localStorage.setItem(rangeStorageKey, option);
        localStorage.removeItem(customStorageKey);
      }
    } catch {
      /* Chart still works without storage. */
    }
    saveCustomWindow(option);
  }
  let hovered = $state<number | null>(null);
  let hoverY = $state(0);
  const dayMs = 86400000;
  const days: Record<string, number> = {
    "1W": 7,
    "2W": 14,
    "1M": 30,
    "3M": 90,
    "6M": 180,
    "1Y": 365,
  };
  let offset = $state(0);
  let available = $derived(
    series.flatMap((s) => s.points.map((p) => p.date)).sort(),
  );
  let earliest = $derived(startDate ?? available[0] ?? today);
  let endpoint = $derived(selectedEnd < earliest ? earliest : selectedEnd);
  const timestamp = (date: string) => Date.parse(`${date}T00:00:00Z`);
  const format = (time: number) => new Date(time).toISOString().slice(0, 10);
  let duration = $derived(
    range === "Custom" && customWindow
      ? (customWindow.end - customWindow.start) / dayMs + 1
      : range === "All time"
        ? Math.max(1, (timestamp(endpoint) - timestamp(earliest)) / dayMs + 1)
        : (days[range as Exclude<Range, "All time">] ?? 90),
  );
  let maxOffset = $derived(
    Math.max(
      0,
      (timestamp(endpoint) - timestamp(earliest)) / dayMs - duration + 1,
    ),
  );
  let windowEnd = $derived(
    customWindow
      ? customWindow.end
      : timestamp(endpoint) - Math.min(offset, maxOffset) * dayMs,
  );
  let windowStart = $derived(
    Math.max(
      startDate ? timestamp(startDate) : -Infinity,
      customWindow
        ? customWindow.start
        : range === "All time"
          ? timestamp(earliest)
          : windowEnd - (duration - 1) * dayMs,
    ),
  );
  let end = $derived(format(windowEnd));
  let start = $derived(format(windowStart));
  const spans = $derived(
    visiblePrograms(programs ?? loadedPrograms, start, end),
  );
  let bottom = $derived(spans.length ? (compact ? 82 : 92) : compact ? 54 : 60);
  let canGoBack = $derived(
    range !== "All time" && windowStart > timestamp(earliest),
  );
  let canGoForward = $derived(
    range !== "All time" && windowEnd < timestamp(endpoint),
  );
  function navigate(direction: -1 | 1) {
    if (sharedWindow !== undefined && !customWindow) {
      customWindow = { start: windowStart, end: windowEnd };
      range = "Custom";
    }
    if (customWindow) {
      const next = shiftWindow(
        customWindow.start / dayMs,
        customWindow.end / dayMs,
        -direction * Math.max(1, Math.floor(duration / 2)),
        timestamp(earliest) / dayMs,
        timestamp(endpoint) / dayMs,
      );
      customWindow = { start: next.start * dayMs, end: next.end * dayMs };
      saveCustomWindow(range);
    } else
      offset = Math.max(
        0,
        Math.min(
          maxOffset,
          offset + direction * Math.max(1, Math.floor(duration / 2)),
        ),
      );
    hovered = null;
  }
  function arrowKey(event: KeyboardEvent) {
    const direction = arrowDirection(event);
    if (!direction || !dates.length) return;
    // Left shows earlier dates, right shows later dates.
    if (direction < 0 ? !canGoBack : !canGoForward) return;
    event.preventDefault();
    navigate(direction < 0 ? 1 : -1);
  }
  function setStart(date: string) {
    if (!validEnd(date) || date < earliest || date >= end) return;
    customWindow = { start: timestamp(date), end: windowEnd };
    range = "Custom";
    hovered = null;
    saveCustomWindow();
  }
  const pointers = new Map<number, number>();
  let gesture: {
    positions: Map<number, number>;
    start: number;
    end: number;
  } | null = null;
  let dragging = $state(false);
  function beginGesture() {
    gesture = {
      positions: new Map(pointers),
      start: windowStart,
      end: windowEnd,
    };
  }
  function pointerDown(event: PointerEvent) {
    if (event.pointerType === "mouse" && event.button !== 0) return;
    if (!(event.currentTarget instanceof SVGElement)) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    pointers.set(event.pointerId, event.clientX);
    beginGesture();
    dragging = true;
    hovered = null;
  }
  function pointerMove(event: PointerEvent) {
    if (!pointers.has(event.pointerId) || !gesture) return;
    pointers.set(event.pointerId, event.clientX);
    const before = [...gesture.positions.values()];
    const now = [...pointers.values()];
    if (now.length >= 2 && before.length >= 2) {
      const originalDistance = Math.abs(before[0] - before[1]);
      if (originalDistance < 5) return;
      const zoomed = zoomWindow(
        gesture.start / dayMs,
        gesture.end / dayMs,
        Math.abs(now[0] - now[1]) / originalDistance,
        timestamp(earliest) / dayMs,
        timestamp(endpoint) / dayMs,
      );
      customWindow = { start: zoomed.start * dayMs, end: zoomed.end * dayMs };
      range = "Custom";
    } else if (now.length === 1) {
      const shift = Math.round(
        ((before[0] - now[0]) /
          (event.currentTarget as SVGElement).getBoundingClientRect().width) *
          duration,
      );
      if (
        gesture.end - gesture.start <=
        timestamp(endpoint) - timestamp(earliest)
      ) {
        const moved = shiftWindow(
          gesture.start / dayMs,
          gesture.end / dayMs,
          shift,
          timestamp(earliest) / dayMs,
          timestamp(endpoint) / dayMs,
        );
        customWindow = { start: moved.start * dayMs, end: moved.end * dayMs };
      }
    }
    hovered = null;
  }
  function pointerUp(event: PointerEvent) {
    pointers.delete(event.pointerId);
    if (pointers.size) beginGesture();
    else {
      gesture = null;
      dragging = false;
      saveCustomWindow(range);
    }
  }
  function wheel(event: WheelEvent) {
    if (dragging || !event.deltaY) return;
    const rect =
      event.currentTarget instanceof SVGElement
        ? event.currentTarget.getBoundingClientRect()
        : null;
    if (!rect?.width) return;
    event.preventDefault();
    const plotX = ((event.clientX - rect.left) / rect.width) * width;
    const anchor = (plotX - left) / (width - left - right);
    const zoomed = zoomWindow(
      windowStart / dayMs,
      windowEnd / dayMs,
      wheelZoomScale(event.deltaY, event.deltaMode),
      timestamp(earliest) / dayMs,
      timestamp(endpoint) / dayMs,
      anchor,
    );
    if (
      zoomed.start === windowStart / dayMs &&
      zoomed.end === windowEnd / dayMs
    )
      return;
    customWindow = { start: zoomed.start * dayMs, end: zoomed.end * dayMs };
    range = "Custom";
    hovered = null;
    saveCustomWindow();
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
  let fixedAxis = $state(false);
  let axisValues = $derived(fixedAxis ? allValues : values);
  let low = $derived(axisValues.length ? Math.min(...axisValues) : 0);
  let high = $derived(axisValues.length ? Math.max(...axisValues) : 1);
  let pad = $derived(Math.max((high - low) * 0.1, 1));
  let min = $derived(low - pad);
  let max = $derived(high + pad);
  const inlineValueLabel = (step: number) =>
    `${Math.round(max - (step * (max - min)) / 4)}${step === 0 && unit ? ` ${unit}` : ""}`;
  let axisButtonXAdjustment = $derived(
    compact
      ? Math.max(
          47,
          ...[0, 1, 2, 3].map(
            (step) => 15 + inlineValueLabel(step).length * 6.4,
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
    run.map((p) => `${x(p.date)},${y(p.value)}`).join(" ");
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
    dash: s.dashed ? "5 4" : undefined,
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
          ].join(" "),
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
    const rect =
      event.currentTarget instanceof SVGElement
        ? event.currentTarget.getBoundingClientRect()
        : null;
    if (!rect || !dates.length) return;
    if (dragging) return;
    const position = ((event.clientX - rect.left) / rect.width) * width;
    hoverY = Math.max(
      top,
      Math.min(
        height - bottom,
        ((event.clientY - rect.top) / rect.height) * height,
      ),
    );
    hovered = dates.reduce(
      (best, date, index) =>
        Math.abs(x(date) - position) < Math.abs(x(dates[best]) - position)
          ? index
          : best,
      0,
    );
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
        ? "th"
        : day % 10 === 1
          ? "st"
          : day % 10 === 2
            ? "nd"
            : day % 10 === 3
              ? "rd"
              : "th";
    return `${day}${suffix} ${new Date(timestamp(date)).toLocaleString("en", { month: "short", timeZone: "UTC" })}`;
  };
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
<div class="time-chart" bind:this={chartElement}>
  <div class="range-controls">
    <label
      >Start date <input
        type="date"
        min={earliest}
        max={format(windowEnd - dayMs)}
        disabled={earliest >= end}
        value={start < earliest ? earliest : start}
        onchange={(event) => setStart(event.currentTarget.value)}
      /></label
    ><label
      >End date <input
        type="date"
        min={earliest}
        max={endDate ?? today}
        value={end}
        onchange={(event) => setEnd(event.currentTarget.value)}
      /></label
    ><button type="button" onclick={() => setEnd(endDate ?? today, true)}
      >{endDate ? "Program end" : "Today"}</button
    >
  </div>
  <div class="range-controls" aria-label="Chart date range">
    {#each ranges as option}<button
        type="button"
        class:active={range === option}
        onclick={() => setRange(option)}>{option}</button
      >{/each}{#if range === "Custom"}<span class="custom-range">Custom</span
      >{/if}
  </div>
  {#if range !== "All time"}
    <div class="range-controls" aria-label="Navigate chart timeline">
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
        onmousemove={move}
        onmouseleave={() => (hovered = null)}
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
              fill="#efece4"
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
              stroke="#b5b0a2"
              stroke-dasharray="3 5"
            />{/if}
          {#if ((year.until - year.from) / dayMs / span) * (width - left - right) > 50}<text
              x={left +
                (((year.from + year.until) / 2 - windowStart) / dayMs / span) *
                  (width - left - right)}
              y={top + 18}
              text-anchor="middle"
              font-size={fontSize}
              font-weight="bold">{year.year}</text
            >{/if}
        {/each}
        {#each [0, 1, 2, 3, 4] as step}
          <line
            x1={left}
            x2={width - right}
            y1={top + (step * (height - top - bottom)) / 4}
            y2={top + (step * (height - top - bottom)) / 4}
            stroke="#d9d5ca"
            stroke-dasharray="4 4"
          />
          {#if !compact}<text
              x={left - 5}
              y={top + (step * (height - top - bottom)) / 4 + 4}
              text-anchor="end"
              font-size={fontSize}
              >{Math.round(max - (step * (max - min)) / 4)}</text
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
            ><path d="M0 0L10 5L0 10z" fill="#0f2a1a" /></marker
          >
        </defs>
        {#if compact}
          <line
            x1={left}
            x2={width - right}
            y1={height - bottom}
            y2={height - bottom}
            stroke="#0f2a1a"
            stroke-width="1.25"
          />
        {:else}
          <line
            x1={left}
            x2={left}
            y1={height - bottom}
            y2={Math.max(6, top - 14)}
            stroke="#0f2a1a"
            stroke-width="1.25"
            marker-end="url(#axis-arrow)"
          />
          <line
            x1={left}
            x2={width - 3}
            y1={height - bottom}
            y2={height - bottom}
            stroke="#0f2a1a"
            stroke-width="1.25"
            marker-end="url(#axis-arrow)"
          />
          <text
            class="axis-title"
            transform={`translate(12 ${top + (height - top - bottom) / 2}) rotate(-90)`}
            text-anchor="middle"
            font-size={fontSize}
            >{series.length === 1 ? series[0].label : "Value"}{unit
              ? ` (${unit})`
              : ""}</text
          >
        {/if}
        <g
          class="axis-scale-toggle"
          role="button"
          tabindex="0"
          aria-label={fixedAxis
            ? "Use flexible vertical axis bounds"
            : "Use full-series vertical axis bounds"}
          aria-pressed={fixedAxis}
          onpointerdown={(event) => event.stopPropagation()}
          onclick={() => (fixedAxis = !fixedAxis)}
          onkeydown={(event) => {
            if (event.key === "Enter" || event.key === " ") {
              event.preventDefault();
              fixedAxis = !fixedAxis;
            }
          }}
        >
          <title
            >{fixedAxis
              ? "Switch to flexible vertical axis bounds"
              : "Switch to full-series vertical axis bounds"}</title
          >
          <circle
            cx={axisButtonX}
            cy={axisButtonY}
            r="11"
            fill="var(--paper)"
            stroke="#0f2a1a"
            stroke-width="1.25"
          />
          {#if fixedAxis}
            <path
              d={`M${axisButtonX} ${axisButtonY - 6}v4m0 0-2-2m2 2 2-2M${axisButtonX} ${axisButtonY + 6}v-4m0 0-2 2m2-2 2 2`}
              fill="none"
              stroke="#0f2a1a"
              stroke-width="1.4"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          {:else}
            <path
              d={`M${axisButtonX} ${axisButtonY - 1}v-5m0 0-2 2m2-2 2 2M${axisButtonX} ${axisButtonY + 1}v5m0 0-2-2m2 2 2-2`}
              fill="none"
              stroke="#0f2a1a"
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
                  fill={s.color}
                  fill-opacity="0.16"
                />{/each}{/if}
            {#if s.innerBand}{#each bandPolygons(s.innerBand) as polygon}<polygon
                  points={polygon}
                  fill={s.color}
                  fill-opacity="0.28"
                />{/each}{/if}
            {@const line = stroke(s)}
            {#each pointRuns(s.points).lines as run}<polyline
                points={polyline(run)}
                fill="none"
                stroke={s.color}
                stroke-opacity={line.opacity}
                stroke-width={line.width}
                stroke-dasharray={line.dash}
              />{/each}
          {/each}
        </g>
        <!-- Markers are unclipped so edge points stay whole; only in-window ones are drawn. -->
        {#each shown as s}
          {#each markerPoints(s) as p}<circle
              cx={x(p.date)}
              cy={y(p.value)}
              r={compact ? 2.5 : 4}
              fill="white"
              stroke={s.color}
              stroke-width={compact ? 1.2 : 2}
            />{/each}
        {/each}
        {#if compact}
          <!-- No y axis on phones: gridline values sit on the plot, above the data. -->
          {#each [0, 1, 2, 3] as step}<text
              class="inline-value"
              x={left + 4}
              y={top + (step * (height - top - bottom)) / 4 - 4}
              font-size={fontSize}>{inlineValueLabel(step)}</text
            >{/each}
        {/if}
        {#each spans as program}
          <a
            href={`/programs/${encodeURIComponent(program.id)}`}
            aria-label={`${program.label}: ${program.started_on} to ${program.ended_on ?? "ongoing"}`}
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
              ? "start"
              : date === ticks.at(-1)
                ? "end"
                : "middle"}
            font-size={fontSize}>{tickLabel(date)}</text
          >{/each}
        {#if hovered !== null}<line
            x1={x(dates[hovered])}
            x2={x(dates[hovered])}
            y1={top}
            y2={height - bottom}
            stroke="#333"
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
          style:transform={`translate(${hoverX > left + (width - left - right) / 2 ? "calc(-100% - 12px)" : "12px"}, ${hoverY > top + (height - top - bottom) / 2 ? "-100%" : "0"})`}
        >
          <strong>{tickLabel(date)} {date.slice(0, 4)}</strong>
          {#each tooltipRows(shown, date) as row}
            <div class="tooltip-row">
              <span class="tooltip-key" style:background={row.color}
              ></span>{row.label}:
              <strong
                >{row.value === null
                  ? "—"
                  : formatValue(row.value, unit, row.signed)}</strong
              >
            </div>
          {/each}
        </div>
      {/if}
    </div>
    {#if spans.length}<div class="chart-legend" aria-label="Program spans">
        {#each spans as program}<a
            href={`/programs/${encodeURIComponent(program.id)}`}
            style:color={program.color}
            >━ {program.label}: {program.started_on} – {program.ended_on ??
              "ongoing"}</a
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
                fill={s.color}
                fill-opacity="0.22"
              />{/if}
            <line
              x1="1"
              x2="31"
              y1="7"
              y2="7"
              stroke={s.color}
              stroke-opacity={line.opacity}
              stroke-width={Math.min(line.width, 3)}
              stroke-dasharray={line.dash}
            />
            {#if duration <= 30 && markedWhenZoomed(s)}<circle
                cx="16"
                cy="7"
                r="3.5"
                fill="white"
                stroke={s.color}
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
