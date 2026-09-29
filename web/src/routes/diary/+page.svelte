<script lang="ts">
  import { onMount } from 'svelte';
  import { api, amount, localDay, moveDay, type DiaryEntry, type TodaySummary } from '$lib/api';
  import AppHeader from '$lib/AppHeader.svelte';
  import PortionPicker from '$lib/PortionPicker.svelte';
  import { isMassOnly, isVolumeOnly, millilitrePortion, portionChoices } from '$lib/portions';

  let date = $state('');
  let entries = $state<DiaryEntry[]>([]);
  let summary = $state<TodaySummary | null>(null);
  let loading = $state(false);
  let error = $state('');
  let request = 0;
  let editing = $state('');
  let editPortions = $state<{ id: string; name: string; grams: number }[]>([]);
  let editPortion = $state('');
  let editQuantity = $state(1);

  async function load(day: string) {
    const current = ++request;
    loading = true;
    error = '';
    entries = [];
    summary = null;
    try {
      const [diary, today] = await Promise.all([
        api<DiaryEntry[]>(`/diary?date=${day}`),
        api<TodaySummary>(`/summary/today?date=${day}&today=${localDay(new Date())}`)
      ]);
      if (current === request) { entries = diary; summary = today; }
    } catch (cause) {
      if (current === request) error = cause instanceof Error ? cause.message : 'Could not load diary';
    } finally {
      if (current === request) loading = false;
    }
  }

  function selectDay(day: string) { if (day) { date = day; void load(day); } }
  onMount(() => selectDay(new URLSearchParams(window.location.search).get('date') || localDay(new Date())));

  async function edit(entry: DiaryEntry) {
    editing = entry.id;
    editPortions = [];
    editPortion = entry.portion_id;
    editQuantity = entry.quantity;
    try {
      const detail = await api<{ portions: { id: string; name: string; grams: number }[] }>(`/foods/${entry.food_id}`);
      if (editing === entry.id) {
        editPortions = detail.portions;
        if (!portionChoices(detail.portions).some((p) => p.id === entry.portion_id)) {
          const ml = isVolumeOnly(entry.portion_name) ? millilitrePortion(detail.portions) : undefined;
          editPortion = ml?.id ?? '1g';
          editQuantity = ml ? entry.grams / ml.grams : entry.grams;
        }
      }
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not load portions'; editing = ''; }
  }

  async function saveAmount(event: SubmitEvent, entry: DiaryEntry) {
    event.preventDefault();
    if (!Number.isFinite(editQuantity) || editQuantity <= 0) return;
    try {
      await api<void>(`/diary/${entry.id}`, { method: 'PATCH',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ portion_id: editPortion, quantity: editQuantity }) });
      editing = '';
      await load(date);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not update amount'; }
  }

  async function remove(entry: DiaryEntry) {
    if (!confirm(`Remove ${entry.food_name}?`)) return;
    try { await api<void>(`/diary/${entry.id}`, { method: 'DELETE' }); await load(date); }
    catch (cause) { error = cause instanceof Error ? cause.message : 'Could not remove entry'; }
  }

  async function setIncomplete(incomplete: boolean) {
    try {
      await api<void>(`/logged-days/${date}`, incomplete ? {
        method: 'PUT', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ complete: false })
      } : { method: 'DELETE' });
      await load(date);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not update day'; }
  }

  const show = (value: number | undefined, suffix = '') =>
    value === undefined ? '—' : `${Math.round(value)}${suffix}`;
</script>

<svelte:head><title>Diary · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Diary" {date} />
  {#if date}
    <nav aria-label="Diary date">
      <button aria-label="Previous day" onclick={() => selectDay(moveDay(date, -1))}>‹</button>
      <label>Day <input type="date" value={date} onchange={(event) => selectDay(event.currentTarget.value)} /></label>
      <button aria-label="Next day" onclick={() => selectDay(moveDay(date, 1))}>›</button>
    </nav>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if loading}<p aria-live="polite">Loading…</p>{/if}
    {#if summary}
      <section class="card" aria-label="Daily totals">
        <div class="calories">
          <strong>{show(amount(summary.diary.nutrients, 'energy'))}</strong>
          <span>kcal logged{summary.target ? ` / ${show(summary.target.calories)} target` : ''}</span>
        </div>
        <div class="macros">
          <span>Protein <strong>{show(amount(summary.diary.nutrients, 'protein'), ' g')}</strong></span>
          <span>Carbs <strong>{show(amount(summary.diary.nutrients, 'carbohydrate'), ' g')}</strong></span>
          <span>Fat <strong>{show(amount(summary.diary.nutrients, 'fat'), ' g')}</strong></span>
        </div>
        {#if summary.diary.entry_count > 0 && date < localDay(new Date())}
          <button class="quiet" onclick={() => setIncomplete(!summary!.diary.incomplete)}>
            {summary.diary.incomplete ? 'Marked incomplete · Undo' : 'Mark day incomplete'}
          </button>
        {:else if date === localDay(new Date())}
          <small>Today’s log is provisional; it will count after today.</small>
        {/if}
      </section>
    {/if}
    <section aria-label="Food entries">
      <h2>Foods</h2>
      {#if !loading && entries.length === 0}<p>No foods logged on this day.</p>{/if}
      <ul>
        {#each entries as entry (entry.id)}
          <li class="card entry">
            <div>
              <strong>{entry.food_name}</strong>
              {#if entry.brand}<small>{entry.brand}</small>{/if}
              <small>{entry.portion_id === '1oz' ? `${Number(entry.quantity.toFixed(2))} oz`
                : /^1\s*mL$/i.test(entry.portion_name)
                ? `${Number(entry.quantity.toFixed(2))} mL`
                : entry.portion_id === '1g' || entry.portion_id === '100g' || isMassOnly(entry.portion_name)
                ? `${Number(entry.grams.toFixed(2))} g` : `${entry.quantity} × ${entry.portion_name}`} · {new Date(entry.eaten_at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', timeZone: entry.time_zone })}</small>
              <small>Protein {show(amount(entry.nutrients, 'protein'), ' g')} · Carbs {show(amount(entry.nutrients, 'carbohydrate'), ' g')} · Fat {show(amount(entry.nutrients, 'fat'), ' g')}</small>
            </div>
            <div class="entry-actions">
              <span>{show(amount(entry.nutrients, 'energy'))} kcal</span>
              <button class="quiet" aria-label={`Edit amount of ${entry.food_name}`} onclick={() => edit(entry)}>Edit</button>
              <button class="quiet" aria-label={`Remove ${entry.food_name}`} onclick={() => remove(entry)}>Remove</button>
            </div>
            {#if editing === entry.id && editPortions.length}
              <form class="edit-form" onsubmit={(event) => saveAmount(event, entry)}>
                <PortionPicker portions={editPortions} bind:portionId={editPortion} bind:quantity={editQuantity} />
                <button class="action" type="submit">Save amount</button>
                <button class="quiet" type="button" onclick={() => editing = ''}>Cancel</button>
              </form>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</main>
