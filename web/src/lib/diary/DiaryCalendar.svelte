<script lang="ts">
  import { ChevronLeft, ChevronRight, CalendarDays } from '@lucide/svelte';
  import { localDay, moveDay } from '../api';
  import {
    centeredWeek,
    monthOf,
    weekOf,
    type WeekStart,
  } from './diary-calendar';
  import { monthWindow, type BalanceTone } from './calendar-balance';
  import { arrowDirection } from '../ui/arrow-keys';
  import { acceptsShortcut, todayKey } from '../ui/shortcuts';
  let {
    date,
    start,
    loggedDates,
    tones = {},
    onSelect,
    onRange,
  }: {
    date: string;
    start: WeekStart;
    loggedDates: string[];
    tones?: Record<string, BalanceTone>;
    onSelect: (date: string) => void;
    onRange?: (from: string, to: string) => void;
  } = $props();
  const toneLabel: Record<BalanceTone, string> = {
    deficit: 'well under target',
    'on-target': 'on target',
    'mild-surplus': 'slightly over target',
    surplus: 'well over target',
  };
  const describe = (day: string) =>
    [
      loggedDates.includes(day) ? 'food logged' : '',
      tones[day] ? toneLabel[tones[day]] : '',
    ]
      .filter(Boolean)
      .join(', ');
  let open = $state(false);
  let month = $state('');
  const weekday = (day: string) =>
    new Date(`${day}T12:00:00`).toLocaleDateString([], { weekday: 'short' });
  function shiftMonth(offset: number) {
    const value = new Date(`${month}T12:00:00`);
    value.setDate(1);
    value.setMonth(value.getMonth() + offset);
    month = localDay(value);
    onRange?.(...monthWindow(month));
  }
  // The selected day lives in the diary, not the URL, so day keys are handled here.
  function dayKey(event: KeyboardEvent) {
    const direction = arrowDirection(event);
    const today = acceptsShortcut(event) && event.key.toUpperCase() === todayKey;
    if (!direction && !today) return;
    event.preventDefault();
    onSelect(direction ? moveDay(date, direction) : localDay(new Date()));
    open = false;
  }
</script>

<svelte:window onkeydown={dayKey} />
<nav aria-label="Diary week">
  <button aria-label="Previous day" onclick={() => onSelect(moveDay(date, -1))}
    ><ChevronLeft size={20} strokeWidth={1.5} aria-hidden="true" /></button
  >
  <div class="week">
    {#each centeredWeek(date) as day}
      <button
        class:logged={loggedDates.includes(day) && !tones[day]}
        data-tone={tones[day]}
        class:selected={day === date}
        class:today={day === localDay(new Date())}
        aria-pressed={day === date}
        aria-label={describe(day) ? `${day}, ${describe(day)}` : day}
        onclick={() => onSelect(day)}
      >
        <small>{weekday(day)}</small>{Number(day.slice(-2))}
      </button>
    {/each}
  </div>
  <button aria-label="Next day" onclick={() => onSelect(moveDay(date, 1))}
    ><ChevronRight size={20} strokeWidth={1.5} aria-hidden="true" /></button
  >
  <button
    aria-label="Open calendar"
    aria-expanded={open}
    onclick={() => {
      month = `${date.slice(0, 7)}-01`;
      open = !open;
      if (open) onRange?.(...monthWindow(month));
    }}><CalendarDays size={20} strokeWidth={1.5} aria-hidden="true" /></button
  >
</nav>
{#if open}
  <section class="card" aria-label="Diary calendar">
    <header>
      <button aria-label="Previous month" onclick={() => shiftMonth(-1)}
        ><ChevronLeft size={20} strokeWidth={1.5} aria-hidden="true" /></button
      >
      <strong
        >{new Date(`${month}T12:00:00`).toLocaleDateString([], {
          month: 'long',
          year: 'numeric',
        })}</strong
      >
      <button aria-label="Next month" onclick={() => shiftMonth(1)}
        ><ChevronRight size={20} strokeWidth={1.5} aria-hidden="true" /></button
      >
    </header>
    <div class="grid">
      {#each weekOf(month, start) as day}<small>{weekday(day)}</small>{/each}
      {#each monthOf(month, start) as day}
        {#if day}<button
            class:logged={loggedDates.includes(day) && !tones[day]}
            data-tone={tones[day]}
            class:selected={day === date}
            class:today={day === localDay(new Date())}
            aria-label={describe(day) ? `${day}, ${describe(day)}` : day}
            aria-pressed={day === date}
            onclick={() => {
              onSelect(day);
              open = false;
            }}>{Number(day.slice(-2))}</button
          >
        {:else}<span></span>{/if}
      {/each}
    </div>
    <p class="legend">
      <small>
        <i class="key" data-tone="deficit"></i> Under by 300+
        <i class="key" data-tone="on-target"></i> On target
        <i class="key" data-tone="mild-surplus"></i> Over by up to 500
        <i class="key" data-tone="surplus"></i> Over by 500+
        <i class="key logged"></i> Logged, no target <i class="key today"></i> Today</small
      >
    </p>
    <div class="jump">
      <label
        >Jump to date <input
          type="date"
          value={date}
          onchange={(event) => {
            if (event.currentTarget.value) {
              onSelect(event.currentTarget.value);
              open = false;
            }
          }}
        /></label
      >
      <button
        class="jump-today"
        onclick={() => {
          onSelect(localDay(new Date()));
          open = false;
        }}>Jump to today</button
      >
    </div>
    <button class="close" onclick={() => (open = false)}>Close calendar</button>
  </section>
{/if}

<style>
  nav,
  header {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }
  nav > button {
    flex: none;
    display: grid;
    place-items: center;
    padding: 0.4rem;
  }
  .week {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    flex: 1;
    min-width: 0;
    gap: 0.25rem;
  }
  button {
    border-radius: 0;
    color: var(--ink);
  }
  .week button,
  .grid button {
    min-width: 0;
    padding: 0.4rem 0.1rem;
    font-family: var(--font-serif);
    font-size: 1.6rem;
    border: 1px solid transparent;
    background: transparent;
    transition: background 160ms ease-out;
  }
  .week button:hover,
  .grid button:hover {
    background: var(--tint);
  }
  .week small {
    display: block;
    font-family: var(--font-sans);
    font-size: 0.7rem;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    overflow-wrap: anywhere;
  }
  @media (max-width: 480px) {
    nav {
      gap: 0.1rem;
    }
    nav > button {
      font-size: 1.5rem;
    }
    .week button {
      font-size: 1.15rem;
      min-height: 2.75rem;
    }
    .week small {
      font-size: 0.75rem;
    }
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 0.2rem;
    text-align: center;
  }
  .week button,
  .grid button {
    font-weight: 700;
  }
  /* Days are coloured by calories against target; logged days without a target use neutral grey. */
  [data-tone='deficit'] {
    --tone-color: #c4d9ef;
  }
  [data-tone='on-target'] {
    --tone-color: #cfe3d3;
  }
  [data-tone='mild-surplus'] {
    --tone-color: #f4e3a0;
  }
  [data-tone='surplus'] {
    --tone-color: #eab3b3;
  }
  [data-tone] {
    background: var(--tone-color) !important;
  }
  .logged {
    background: #e4e1d8 !important;
  }
  .today {
    background: #f9dce4 !important;
  }
  /* Today stays pink; its band shows along the bottom edge. */
  .today[data-tone] {
    box-shadow: inset 0 -5px 0 var(--tone-color);
  }
  .week button.selected,
  .grid button.selected {
    background: var(--ink) !important;
    color: var(--paper);
  }
  .selected small {
    color: var(--paper);
  }
  .key {
    display: inline-block;
    width: 0.8rem;
    height: 0.8rem;
    margin: 0 0.25rem 0 0.5rem;
    vertical-align: middle;
  }
  .key[data-tone] {
    background: var(--tone-color);
  }
  .key.logged {
    background: #e4e1d8;
  }
  .key.today {
    background: #f9dce4;
  }
  .jump {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 1rem;
  }
  .jump label {
    flex: 1;
    min-width: 10rem;
  }
  .jump-today,
  .close {
    border: 1px solid var(--ink);
    background: transparent;
    padding: 0.6rem 1rem;
    margin-bottom: 1rem;
    font-size: 0.8rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    transition: background 160ms ease-out;
  }
  .jump-today {
    background: var(--ink);
    color: var(--paper);
  }
  .jump-today:hover {
    background: var(--ink-hover);
  }
  .close {
    border-color: var(--hairline-strong);
    margin-bottom: 0;
  }
  .close:hover {
    background: var(--tint);
  }
  .grid small {
    font-size: 0.7rem;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    padding: 0.25rem 0;
  }
  section header strong {
    font-family: var(--font-serif);
    font-size: 1.5rem;
  }
  header {
    justify-content: space-between;
    margin-bottom: 0.75rem;
  }
</style>
