<script lang="ts">
  import { ChevronLeft, ChevronRight } from '@lucide/svelte';
  import { monthOf, weekOf } from '$lib/diary/diary-calendar';
  import {
    dayRole,
    idle,
    previewPeriod,
    shiftMonth,
    tapDay,
    type Selection,
  } from './date-range';

  /** One calendar for a chart period. Tap (or click) two days, or press and
   * drag across them; tap the start or end to move just that end. It stays
   * open so the period can be adjusted until Done. */
  let {
    start,
    end,
    min,
    max,
    onSelect,
    onDone,
  }: {
    start: string;
    end: string;
    min: string;
    max: string;
    onSelect: (start: string, end: string) => void;
    onDone: () => void;
  } = $props();

  const monthStart = (date: string) => `${date.slice(0, 7)}-01`;
  // Open on the month the chart currently ends in.
  // svelte-ignore state_referenced_locally
  let month = $state(monthStart(end));
  let selection = $state<Selection>(idle);
  /** The day under the mouse, or under the finger while dragging. */
  let hover = $state<string | null>(null);
  /** A press in progress: where it began, and whether it was a pick-up. */
  let press: { day: string; pointer: number } | null = null;

  const period = $derived({ start, end });
  const shown = $derived(previewPeriod(selection, period, hover));
  const weekdays = $derived(
    weekOf(month, 'monday').map((day) =>
      new Date(`${day}T12:00:00`).toLocaleDateString([], {
        weekday: 'narrow',
      }),
    ),
  );
  const label = (day: string, options: Intl.DateTimeFormatOptions) =>
    new Date(`${day}T12:00:00`).toLocaleDateString([], options);
  const short = (day: string) => label(day, { day: 'numeric', month: 'short' });
  const usable = (day: string | null): day is string =>
    !!day && day >= min && day <= max;

  function tap(day: string) {
    const next = tapDay(selection, day, period);
    selection = next.selection;
    if (next.period) onSelect(next.period.start, next.period.end);
  }
  const dayAt = (x: number, y: number) =>
    (
      document.elementFromPoint(x, y) as HTMLElement | null
    )?.closest<HTMLElement>('[data-day]')?.dataset.day ?? null;

  // A press acts at once (first tap, or picking up an end); releasing on a
  // different day finishes a drag, so touch can preview the range too.
  function pointerDown(event: PointerEvent, day: string) {
    if (event.button !== 0 || !usable(day)) return;
    press = { day, pointer: event.pointerId };
    hover = day;
    tap(day);
  }
  function pointerMove(event: PointerEvent) {
    if (press?.pointer === event.pointerId) {
      const day = dayAt(event.clientX, event.clientY);
      if (usable(day)) hover = day;
    }
  }
  function pointerUp(event: PointerEvent) {
    if (press?.pointer !== event.pointerId) return;
    const from = press.day;
    press = null;
    const day = dayAt(event.clientX, event.clientY);
    if (usable(day) && day !== from && selection.mode !== 'idle') tap(day);
    if (event.pointerType !== 'mouse') hover = null;
  }
  // Keyboard activation still works through click; pointer clicks are
  // already handled on press and release.
  function click(event: MouseEvent, day: string) {
    if (event.detail === 0) tap(day);
  }

  const hint = $derived(
    selection.mode === 'anchor'
      ? `From ${short(selection.day)}: now pick the end date`
      : selection.mode === 'move'
        ? `Pick a new ${selection.edge} date (now ${short(period[selection.edge])})`
        : 'Tap the start or end to move it, or pick two other days. You can also drag across dates.',
  );
</script>

<div class="date-range-picker" role="group" aria-label="Choose dates">
  <header>
    <button
      type="button"
      aria-label="Previous month"
      disabled={month <= monthStart(min)}
      onclick={() => (month = shiftMonth(month, -1))}
      ><ChevronLeft size={18} aria-hidden="true" /></button
    >
    <strong>{label(month, { month: 'long', year: 'numeric' })}</strong>
    <button
      type="button"
      aria-label="Next month"
      disabled={month >= monthStart(max)}
      onclick={() => (month = shiftMonth(month, 1))}
      ><ChevronRight size={18} aria-hidden="true" /></button
    >
  </header>
  <p class="period">
    <strong>{short(shown.start)} – {short(shown.end)}</strong>
  </p>
  <p class="hint" aria-live="polite">{hint}</p>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="grid"
    onpointermove={pointerMove}
    onpointerup={pointerUp}
    onpointercancel={() => (press = null)}
    onpointerleave={(event) => {
      if (event.pointerType === 'mouse' && !press) hover = null;
    }}
  >
    {#each weekdays as weekday, index (index)}<small>{weekday}</small>{/each}
    {#each monthOf(month, 'monday') as day, index (day ?? `pad-${index}`)}
      {#if day}
        {@const role = dayRole(day, shown)}
        {@const lifted =
          selection.mode === 'move' &&
          day === (selection.edge === 'start' ? shown.start : shown.end)}
        <button
          type="button"
          data-day={day}
          class:start={role === 'start'}
          class:end={role === 'end'}
          class:between={role === 'between'}
          class:lifted
          disabled={!usable(day)}
          aria-pressed={role === 'start' || role === 'end'}
          aria-label={label(day, {
            weekday: 'long',
            day: 'numeric',
            month: 'long',
            year: 'numeric',
          })}
          onpointerenter={(event) => {
            if (event.pointerType === 'mouse') hover = day;
          }}
          onpointerdown={(event) => pointerDown(event, day)}
          onclick={(event) => click(event, day)}>{Number(day.slice(8))}</button
        >
      {:else}<span></span>{/if}
    {/each}
  </div>
  <div class="actions">
    <button type="button" class="done" onclick={onDone}>Done</button>
  </div>
</div>

<style>
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0 0 0.25rem;
  }
  header strong {
    font-size: 0.95rem;
  }
  header button {
    display: grid;
    place-items: center;
    width: 2rem;
    height: 2rem;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
  }
  .period {
    margin: 0;
    font-size: 0.85rem;
  }
  .hint {
    margin: 0.1rem 0 0.5rem;
    font-size: 0.75rem;
    color: var(--ink-soft);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    row-gap: 0.15rem;
    text-align: center;
    /* Dragging across days must not scroll or zoom the page. */
    touch-action: none;
  }
  small {
    padding: 0.2rem 0;
    font-size: 0.68rem;
    font-weight: 600;
    color: var(--ink-faint);
  }
  .grid button {
    aspect-ratio: 1;
    min-width: 0;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    font-size: 0.85rem;
    font-variant-numeric: tabular-nums;
    -webkit-tap-highlight-color: transparent;
  }
  /* Hover only where a mouse can hover, and never over a chosen day:
     touch screens otherwise keep the last tapped day "hovered". */
  @media (hover: hover) {
    .grid button:not(.start):not(.end):not(.between):hover:not(:disabled) {
      background: var(--tint);
    }
  }
  /* The period reads as one band from the start to the end day. */
  .grid button.between {
    border-radius: 0;
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .grid button.start,
  .grid button.end {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 700;
  }
  /* The end being moved is ringed. */
  .grid button.lifted {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 0.5rem;
  }
  .done {
    padding: 0.4rem 1rem;
    border-color: transparent;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .done:hover:not(:disabled) {
    background: var(--accent-hover);
  }
</style>
