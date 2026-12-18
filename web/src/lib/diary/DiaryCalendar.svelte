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
    const today =
      acceptsShortcut(event) && event.key.toUpperCase() === todayKey;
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
    gap: 0.35rem;
  }
  nav {
    margin: 0 0 0.5rem;
  }
  nav > button {
    flex: none;
    display: grid;
    place-items: center;
    width: 2.5rem;
    height: 2.5rem;
    padding: 0;
    border: 1px solid var(--hairline);
    border-radius: 999px;
    background: var(--surface);
    color: var(--ink-soft);
    box-shadow: var(--shadow-sm);
  }
  nav > button:hover {
    color: var(--ink);
    background: var(--surface-2);
  }
  .week {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    flex: 1;
    min-width: 0;
    gap: 0.35rem;
  }
  button {
    color: var(--ink);
  }
  .week button,
  .grid button {
    min-width: 0;
    border: 0;
    border-radius: 14px;
    background: transparent;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
    transition:
      background-color 180ms ease-out,
      color 180ms ease-out,
      box-shadow 180ms ease-out;
  }
  .week button {
    display: grid;
    justify-items: center;
    gap: 0.15rem;
    padding: 0.5rem 0.1rem 0.55rem;
    font-size: 1.15rem;
    line-height: 1.1;
  }
  .grid button {
    aspect-ratio: 1;
    padding: 0;
    font-size: 0.95rem;
    border-radius: 999px;
  }
  .week button:hover,
  .grid button:hover {
    background: var(--tint);
  }
  .week small {
    display: block;
    font-size: 0.66rem;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    overflow-wrap: anywhere;
  }
  @media (max-width: 480px) {
    nav {
      gap: 0.15rem;
    }
    nav > button {
      width: 2.1rem;
      height: 2.1rem;
    }
    .week {
      gap: 0.15rem;
    }
    .week button {
      font-size: 1rem;
      min-height: 2.75rem;
      border-radius: 12px;
    }
    .week small {
      font-size: 0.6rem;
      letter-spacing: 0.02em;
    }
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 0.3rem;
    text-align: center;
  }
  /* Days are tinted by calories against target; logged days without a target use neutral grey. */
  [data-tone='deficit'] {
    --tone-color: var(--tone-deficit);
  }
  [data-tone='on-target'] {
    --tone-color: var(--tone-on-target);
  }
  [data-tone='mild-surplus'] {
    --tone-color: var(--tone-mild-surplus);
  }
  [data-tone='surplus'] {
    --tone-color: var(--tone-surplus);
  }
  [data-tone] {
    background: color-mix(
      in srgb,
      var(--tone-color) 18%,
      transparent
    ) !important;
  }
  .logged {
    background: var(--surface-3) !important;
  }
  /* Today is ringed so it stays visible on top of any tint. */
  .today {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .week button.selected,
  .grid button.selected {
    background: var(--accent) !important;
    color: var(--on-accent);
    box-shadow: 0 8px 18px -8px var(--accent);
  }
  .selected small {
    color: var(--on-accent);
  }
  .key {
    display: inline-block;
    width: 0.8rem;
    height: 0.8rem;
    margin: 0 0.25rem 0 0.6rem;
    border-radius: 999px;
    vertical-align: middle;
  }
  .key[data-tone] {
    background: color-mix(
      in srgb,
      var(--tone-color) 45%,
      transparent
    ) !important;
  }
  .key.logged {
    background: var(--surface-3);
  }
  .key.today {
    background: transparent;
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .legend {
    line-height: 2;
  }
  .jump {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 0.75rem;
  }
  .jump label {
    flex: 1;
    min-width: 10rem;
  }
  .jump-today,
  .close {
    padding: 0.65rem 1.1rem;
    margin-bottom: 1rem;
    font-size: 0.9rem;
    font-weight: 600;
  }
  .jump-today {
    border: 1px solid transparent;
    background: var(--accent);
    color: var(--on-accent);
  }
  .jump-today:hover {
    background: var(--accent-hover);
  }
  .close {
    margin-bottom: 0;
  }
  .grid small {
    font-size: 0.66rem;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-faint);
    padding: 0.25rem 0;
  }
  section header strong {
    font-size: 1.15rem;
    letter-spacing: -0.02em;
  }
  header {
    justify-content: space-between;
    margin-bottom: 0.75rem;
  }
  header button {
    display: grid;
    place-items: center;
    width: 2.25rem;
    height: 2.25rem;
    padding: 0;
    border-radius: 999px;
  }
</style>
