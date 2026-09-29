<script lang="ts">
  import { localDay, moveDay } from './api';
  import { monthOf, weekOf, type WeekStart } from './diary-calendar';
  let { date, start, loggedDates, onSelect }: {
    date: string; start: WeekStart; loggedDates: string[]; onSelect: (date: string) => void;
  } = $props();
  let open = $state(false);
  let month = $state('');
  const weekday = (day: string) => new Date(`${day}T12:00:00`).toLocaleDateString([], { weekday: 'short' });
  function shiftMonth(offset: number) {
    const value = new Date(`${month}T12:00:00`);
    value.setDate(1); value.setMonth(value.getMonth() + offset);
    month = localDay(value);
  }
</script>
<nav aria-label="Diary week">
  <button aria-label="Previous week" onclick={() => onSelect(moveDay(date, -7))}>‹</button>
  <div class="week">
    {#each weekOf(date, start) as day}
      <button class:selected={day === date} class:today={day === localDay(new Date())}
        aria-pressed={day === date} aria-label={day} onclick={() => onSelect(day)}>
        <small>{weekday(day)}</small>{Number(day.slice(-2))}
      </button>
    {/each}
  </div>
  <button aria-label="Next week" onclick={() => onSelect(moveDay(date, 7))}>›</button>
  <button aria-label="Open calendar" aria-expanded={open} onclick={() => { month = `${date.slice(0, 7)}-01`; open = !open; }}>📅</button>
</nav>
{#if open}
  <section class="card" aria-label="Diary calendar">
    <header>
      <button aria-label="Previous month" onclick={() => shiftMonth(-1)}>‹</button>
      <strong>{new Date(`${month}T12:00:00`).toLocaleDateString([], { month: 'long', year: 'numeric' })}</strong>
      <button aria-label="Next month" onclick={() => shiftMonth(1)}>›</button>
    </header>
    <div class="grid">
      {#each weekOf(month, start) as day}<small>{weekday(day)}</small>{/each}
      {#each monthOf(month, start) as day}
        {#if day}<button class:logged={loggedDates.includes(day)} class:selected={day === date}
          aria-label={`${day}${loggedDates.includes(day) ? ', food logged' : ''}`} aria-pressed={day === date}
          onclick={() => { onSelect(day); open = false; }}>{Number(day.slice(-2))}</button>
        {:else}<span></span>{/if}
      {/each}
    </div>
    <p><small>Blue dates have diary entries.</small></p>
    <label>Jump to date <input type="date" value={date} onchange={(event) => { if (event.currentTarget.value) { onSelect(event.currentTarget.value); open = false; } }} /></label>
    <button onclick={() => open = false}>Close calendar</button>
  </section>
{/if}
<style>
  nav, header { display: flex; align-items: center; gap: .25rem; }
  nav > button { flex: none; padding: .4rem .15rem; }
  .week { display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); flex: 1; min-width: 0; }
  .week button { min-width: 0; padding: .4rem .1rem; font-size: 1.5rem; }
  .week small { display: block; font-size: .875rem; overflow-wrap: anywhere; }
  @media (max-width: 480px) {
    nav { gap: .1rem; }
    nav > button { font-size: 1.5rem; }
    .week button { font-size: 1rem; min-height: 2.75rem; }
    .week small { font-size: .75rem; }
  }
  .grid { display: grid; grid-template-columns: repeat(7, 1fr); gap: .2rem; text-align: center; }
  .logged { background: #d7edff; }
  .selected { outline: 2px solid #2563eb; outline-offset: -2px; }
  .today { font-weight: bold; text-decoration: underline; }
  header { justify-content: space-between; margin-bottom: .75rem; }
</style>
