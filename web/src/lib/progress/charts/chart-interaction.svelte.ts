import { resizeWindow, shiftWindow, zoomWindow } from './chart-window';
import { rangeDays, type PresetRange } from './chart-ranges';

export type DateWindow = { start: number; end: number } | null;
export type ChartRange = PresetRange | 'Custom';
export type ChartView = {
  range: ChartRange;
  selectedEnd: string;
  customWindow: DateWindow;
  offset: number;
};
export type ChartSession = { view: ChartView | null };

/** The caller chooses visit retention and defaults; the renderer gets one view. */
export function initialChartView(
  today: string,
  defaultRange: Exclude<ChartRange, 'Custom'>,
  saved?: ChartView | null,
): ChartView {
  return {
    range: saved?.range ?? defaultRange,
    selectedEnd: saved?.selectedEnd ?? today,
    customWindow: saved?.customWindow ?? null,
    offset: saved?.offset ?? 0,
  };
}

const dayMs = 86400000;
const timestamp = (date: string) => Date.parse(`${date}T00:00:00Z`);
const format = (time: number) => new Date(time).toISOString().slice(0, 10);
const days: Record<string, number> = rangeDays;

interface Options {
  today: string;
  initial: ChartView;
  dates: () => string[];
  startDate: () => string | undefined;
  endDate: () => string | undefined;
  linked: () => boolean;
}

/** Reactive interaction ownership; geometry and SVG event capture stay in the view.
 * Bounds are live inputs, not snapshots of a report or a viewport. */
export function createChartInteraction(options: Options) {
  const { today, initial } = options;
  let range = $state<ChartRange>(initial.range);
  let selectedEnd = $state(initial.selectedEnd);
  let customWindow = $state<DateWindow>(initial.customWindow);
  let offset = $state(initial.offset);
  let hovered = $state<number | null>(null);
  let hoverY = $state(0);
  let fixedAxis = $state(false);
  let dragging = $state(false);
  const pointers = new Map<number, number>();
  let gesture: { positions: Map<number, number>; start: number; end: number } | null = null;

  const earliest = () => options.startDate() ?? options.dates()[0] ?? today;
  const endpoint = () => selectedEnd < earliest() ? earliest() : selectedEnd;
  const duration = () =>
    range === 'Custom' && customWindow
      ? (customWindow.end - customWindow.start) / dayMs + 1
      : range === 'All time'
        ? Math.max(1, (timestamp(endpoint()) - timestamp(earliest())) / dayMs + 1)
        : (days[range] ?? 90);
  const maxOffset = () => Math.max(
    0, (timestamp(endpoint()) - timestamp(earliest())) / dayMs - duration() + 1,
  );
  const windowEnd = () => customWindow
    ? customWindow.end
    : timestamp(endpoint()) - Math.min(offset, maxOffset()) * dayMs;
  const windowStart = () => Math.max(
    options.startDate() ? timestamp(options.startDate()!) : -Infinity,
    customWindow
      ? customWindow.start
      : range === 'All time'
        ? timestamp(earliest())
        : windowEnd() - (duration() - 1) * dayMs,
  );
  const validEnd = (date: string) =>
    /^\d{4}-\d{2}-\d{2}$/.test(date) &&
    !Number.isNaN(Date.parse(`${date}T00:00:00Z`)) &&
    new Date(`${date}T00:00:00Z`).toISOString().slice(0, 10) === date &&
    date <= today;
  const beginGesture = () => {
    gesture = { positions: new Map(pointers), start: windowStart(), end: windowEnd() };
  };

  return {
    get range() { return range; },
    get selectedEnd() { return selectedEnd; },
    get customWindow() { return customWindow; },
    get hovered() { return hovered; },
    get hoverY() { return hoverY; },
    get dragging() { return dragging; },
    get fixedAxis() { return fixedAxis; },
    get earliest() { return earliest(); },
    get endpoint() { return endpoint(); },
    get duration() { return duration(); },
    get windowStart() { return windowStart(); },
    get windowEnd() { return windowEnd(); },
    get canGoBack() { return range !== 'All time' && windowStart() > timestamp(earliest()); },
    get canGoForward() { return range !== 'All time' && windowEnd() < timestamp(endpoint()); },
    get view(): ChartView { return { range, selectedEnd, customWindow, offset }; },
    mount() {
      const end = options.endDate();
      if (end && end < today) selectedEnd = end;
    },
    syncWindow(shared: DateWindow) {
      if (shared?.start === customWindow?.start && shared?.end === customWindow?.end) return;
      customWindow = shared;
      if (shared) range = 'Custom';
      else if (range === 'Custom') range = 'All time';
      hovered = null;
    },
    setEnd(date: string, preserveWindow = false) {
      const previous = { start: windowStart(), end: windowEnd() };
      const end = options.endDate();
      selectedEnd = validEnd(date) ? end && date > end ? end : date : (end ?? today);
      offset = 0;
      if (preserveWindow)
        customWindow = shiftWindow(
          previous.start, previous.end, timestamp(selectedEnd) - previous.end,
          timestamp(earliest()), timestamp(selectedEnd),
        );
      else if (customWindow)
        customWindow = {
          start: Math.max(timestamp(earliest()),
            Math.min(customWindow.start, timestamp(selectedEnd) - dayMs)),
          end: timestamp(selectedEnd),
        };
      hovered = null;
    },
    setRange(option: Exclude<ChartRange, 'Custom'>) {
      const resized = option === 'All time' ? null : resizeWindow(
        windowStart() / dayMs, windowEnd() / dayMs, days[option],
        timestamp(earliest()) / dayMs, timestamp(endpoint()) / dayMs,
      );
      range = option;
      customWindow = resized
        ? { start: resized.start * dayMs, end: resized.end * dayMs } : null;
      offset = 0;
      hovered = null;
    },
    navigate(direction: -1 | 1) {
      if (options.linked() && !customWindow) {
        customWindow = { start: windowStart(), end: windowEnd() };
        range = 'Custom';
      }
      if (customWindow) {
        const next = shiftWindow(
          customWindow.start / dayMs, customWindow.end / dayMs,
          -direction * Math.max(1, Math.floor(duration() / 2)),
          timestamp(earliest()) / dayMs, timestamp(endpoint()) / dayMs,
        );
        customWindow = { start: next.start * dayMs, end: next.end * dayMs };
      } else offset = Math.max(0, Math.min(
        maxOffset(), offset + direction * Math.max(1, Math.floor(duration() / 2)),
      ));
      hovered = null;
    },
    setStart(date: string) {
      if (!validEnd(date) || date < earliest() || date >= format(windowEnd())) return;
      customWindow = { start: timestamp(date), end: windowEnd() };
      range = 'Custom';
      hovered = null;
    },
    /** Show an exact period, e.g. two dates picked in a calendar (either order).
     * Dates outside the data or program are clamped; a single day is ignored. */
    setPeriod(start: string, end: string) {
      if (!validEnd(start) || !validEnd(end)) return;
      const [from, to] = start <= end ? [start, end] : [end, start];
      const limit = options.endDate();
      const last = limit && to > limit ? limit : to;
      const first = from < earliest() ? earliest() : from;
      if (first >= last) return;
      selectedEnd = last;
      offset = 0;
      customWindow = { start: timestamp(first), end: timestamp(last) };
      range = 'Custom';
      hovered = null;
    },
    hasPointer(id: number) { return pointers.has(id); },
    pointerDown(id: number, x: number) {
      pointers.set(id, x);
      beginGesture();
      dragging = true;
      hovered = null;
    },
    pointerMove(id: number, x: number, width: number) {
      if (!pointers.has(id) || !gesture) return;
      pointers.set(id, x);
      const before = [...gesture.positions.values()];
      const now = [...pointers.values()];
      if (now.length >= 2 && before.length >= 2) {
        const originalDistance = Math.abs(before[0] - before[1]);
        if (originalDistance < 5) return;
        const zoomed = zoomWindow(
          gesture.start / dayMs, gesture.end / dayMs,
          Math.abs(now[0] - now[1]) / originalDistance,
          timestamp(earliest()) / dayMs, timestamp(endpoint()) / dayMs,
        );
        customWindow = { start: zoomed.start * dayMs, end: zoomed.end * dayMs };
        range = 'Custom';
      } else if (now.length === 1) {
        const shift = Math.round(((before[0] - now[0]) / width) * duration());
        if (gesture.end - gesture.start <= timestamp(endpoint()) - timestamp(earliest())) {
          const moved = shiftWindow(
            gesture.start / dayMs, gesture.end / dayMs, shift,
            timestamp(earliest()) / dayMs, timestamp(endpoint()) / dayMs,
          );
          customWindow = { start: moved.start * dayMs, end: moved.end * dayMs };
        }
      }
      hovered = null;
    },
    pointerUp(id: number) {
      pointers.delete(id);
      if (pointers.size) beginGesture();
      else { gesture = null; dragging = false; }
    },
    cancel() {
      pointers.clear();
      gesture = null;
      dragging = false;
      hovered = null;
    },
    zoom(scale: number, anchor: number) {
      const zoomed = zoomWindow(
        windowStart() / dayMs, windowEnd() / dayMs, scale,
        timestamp(earliest()) / dayMs, timestamp(endpoint()) / dayMs, anchor,
      );
      if (zoomed.start === windowStart() / dayMs && zoomed.end === windowEnd() / dayMs) return;
      customWindow = { start: zoomed.start * dayMs, end: zoomed.end * dayMs };
      range = 'Custom';
      hovered = null;
    },
    hover(index: number, y: number) { hoverY = y; hovered = index; },
    clearHover() { hovered = null; },
    toggleAxis() { fixedAxis = !fixedAxis; },
  };
}
