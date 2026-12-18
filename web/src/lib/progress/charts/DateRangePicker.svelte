<script lang="ts">
  import { ChevronLeft, ChevronRight } from '@lucide/svelte';
  import { monthOf, weekOf } from '$lib/diary/diary-calendar';
  import { dayRole, pickDay, shiftMonth } from './date-range';

  /** One calendar: click a start day, then an end day. */
  let {
    start,
    end,
    min,
    max,
    onSelect,
  }: {
    start: string;
    end: string;
    min: string;
    max: string;
    onSelect: (start: string, end: string) => void;
  } = $props();

  const monthStart = (date: string) => `${date.slice(0, 7)}-01`;
  // Open on the month the chart currently ends in.
  // svelte-ignore state_referenced_locally
  let month = $state(monthStart(end));
  let anchor = $state<string | null>(null);
  let hover = $state<string | null>(null);

  const weekdays = $derived(
    weekOf(month, 'monday').map((day) =>
      new Date(`${day}T12:00:00`).toLocaleDateString([], {
        weekday: 'narrow',
      }),
    ),
  );
  const label = (day: string, options: Intl.DateTimeFormatOptions) =>
    new Date(`${day}T12:00:00`).toLocaleDateString([], options);
  const role = (day: string) =>
    anchor ? dayRole(day, anchor, hover ?? anchor) : dayRole(day, start, end);

  function pick(day: string) {
    const next = pickDay(anchor, day);
    anchor = next.anchor;
    if (next.period) onSelect(next.period.start, next.period.end);
  }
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
  <p class="hint" aria-live="polite">
    {anchor
      ? `From ${label(anchor, { day: 'numeric', month: 'short' })} — now pick the end date`
      : 'Pick a start date, then an end date'}
  </p>
  <div class="grid">
    {#each weekdays as weekday, index (index)}<small>{weekday}</small>{/each}
    {#each monthOf(month, 'monday') as day, index (day ?? `pad-${index}`)}
      {#if day}
        {@const dayRoleName = role(day)}
        <button
          type="button"
          class:start={dayRoleName === 'start'}
          class:end={dayRoleName === 'end'}
          class:between={dayRoleName === 'between'}
          disabled={day < min || day > max}
          aria-pressed={dayRoleName === 'start' || dayRoleName === 'end'}
          aria-label={label(day, {
            weekday: 'long',
            day: 'numeric',
            month: 'long',
            year: 'numeric',
          })}
          onpointerenter={() => (hover = day)}
          onfocus={() => (hover = day)}
          onclick={() => pick(day)}>{Number(day.slice(8))}</button
        >
      {:else}<span></span>{/if}
    {/each}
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
  .hint {
    margin: 0 0 0.5rem;
    font-size: 0.78rem;
    color: var(--ink-soft);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    row-gap: 0.15rem;
    text-align: center;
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
  }
  .grid button:hover:not(:disabled) {
    background: var(--tint);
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
</style>
