<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { api, amount, localDay, type DiaryEntry, type TodaySummary } from '$lib/api';
  import AppHeader from '$lib/AppHeader.svelte';
  import { diaryNutrients as keys, diaryTotals } from '$lib/diary-totals';
  import PortionPicker from '$lib/PortionPicker.svelte';
  import DiaryCalendar from '$lib/DiaryCalendar.svelte';
  import type { WeekStart } from '$lib/diary-calendar';
  let weekStart = $state<WeekStart>('monday');
  let loggedDates = $state<string[]>([]);
  import { isMassOnly, isVolumeOnly, millilitrePortion, portionChoices } from '$lib/portions';

  let date = $state('');
  let entries = $state<DiaryEntry[]>([]);
  let summary = $state<TodaySummary | null>(null);
  let totalsView = $state<'remaining' | 'consumed'>('remaining');
  const dailyValues = $derived(summary ? diaryTotals(summary, totalsView) : []);
  let loading = $state(false);
  let error = $state('');
  let request = 0;
  let editing = $state('');
  let editPortions = $state<{ id: string; name: string; grams: number }[]>([]);
  let editPortion = $state('');
  let editQuantity = $state(1);
  let selected = $state<string[]>([]);
  let destination = $state('');
  let transferring = $state(false);
  const hourOf = (entry: DiaryEntry) => new Intl.DateTimeFormat('en-GB', {
    hour: '2-digit', hourCycle: 'h23', timeZone: entry.time_zone
  }).format(new Date(entry.eaten_at));
  const groups = $derived(Object.entries(entries.reduce<Record<string, DiaryEntry[]>>((byHour, entry) => {
    (byHour[hourOf(entry)] ??= []).push(entry);
    return byHour;
  }, {})).sort(([a], [b]) => a.localeCompare(b))
    .map(([hour, items]) => ({ hour, items, totals: keys.map((key) =>
      items.reduce((sum, item) => sum + (amount(item.nutrients, key) ?? 0), 0)) })));
  const allSelected = (items: DiaryEntry[]) => items.length > 0 && items.every((item) => selected.includes(item.id));
  function toggle(items: DiaryEntry[]) {
    const ids = new Set(selected);
    if (allSelected(items)) items.forEach((item) => ids.delete(item.id));
    else items.forEach((item) => ids.add(item.id));
    selected = [...ids];
  }
  async function transfer(copy: boolean) {
    if (!destination || !selected.length) return;
    const when = new Date(destination);
    if (Number.isNaN(when.getTime())) { error = 'Choose a valid destination'; return; }
    transferring = true; error = '';
    try {
      await api<void>('/diary/transfer', { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ ids: selected, eaten_at: when.toISOString(),
          local_date: localDay(when), time_zone: Intl.DateTimeFormat().resolvedOptions().timeZone, copy }) });
      selected = [];
      await load(date);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not transfer entries'; }
    finally { transferring = false; }
  }
  async function createRecipe() {
    const items = entries.filter((entry) => selected.includes(entry.id));
    sessionStorage.setItem('recipe-from-diary', JSON.stringify(items.map((entry) => ({
      food_id: entry.food_id, name: entry.food_name, brand: entry.brand, grams: entry.grams
    }))));
    await goto('/recipe');
  }

  async function load(day: string) {
    const current = ++request;
    loading = true;
    error = '';
    entries = [];
    selected = [];
    summary = null;
    try {
      const [diary, today, dates] = await Promise.all([
        api<DiaryEntry[]>(`/diary?date=${day}`),
        api<TodaySummary>(`/summary/today?date=${day}&today=${localDay(new Date())}`),
        api<string[]>('/diary/dates')
      ]);
      if (current === request) { entries = diary; summary = today; loggedDates = dates; }
    } catch (cause) {
      if (current === request) error = cause instanceof Error ? cause.message : 'Could not load diary';
    } finally {
      if (current === request) loading = false;
    }
  }

  function selectDay(day: string) { if (day) { date = day; destination = `${day}T12:00`; void load(day); } }
  onMount(() => {
    selectDay(new URLSearchParams(window.location.search).get('date') || localDay(new Date()));
    void api<{ week_start: WeekStart }>('/preferences').then((preferences) => weekStart = preferences.week_start)
      .catch(() => { error = 'Could not load week preferences'; });
  });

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

  async function removeSelected() {
    const ids = [...selected];
    if (!ids.length || !confirm(`Remove ${ids.length} selected food ${ids.length === 1 ? 'entry' : 'entries'}?`)) return;
    transferring = true; error = '';
    try {
      await Promise.all(ids.map((id) => api<void>(`/diary/${id}`, { method: 'DELETE' })));
      await load(date);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not remove selected entries';
      await load(date);
      error = cause instanceof Error ? cause.message : 'Could not remove selected entries';
    } finally { transferring = false; }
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
    <DiaryCalendar {date} start={weekStart} {loggedDates} onSelect={selectDay} />
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if loading}<p aria-live="polite">Loading…</p>{/if}
    {#if summary}
      <section class="card" aria-label="Daily totals">
        <div role="tablist" aria-label="Daily nutrition">
          <button role="tab" aria-selected={totalsView === 'remaining'} onclick={() => totalsView = 'remaining'}>Remaining</button>
          <button role="tab" aria-selected={totalsView === 'consumed'} onclick={() => totalsView = 'consumed'}>Consumed</button>
        </div>
        <div role="tabpanel" aria-label={totalsView === 'remaining' ? 'Remaining nutrition' : 'Consumed nutrition'}>
          <div class="calories">
            <strong>{show(dailyValues[0])}</strong>
            <span>kcal {totalsView}{summary.target ? ` / ${show(summary.target.calories)} target` : ''}</span>
          </div>
          <div class="macros">
            <span>Protein <strong>{show(dailyValues[1], ' g')}</strong></span>
            <span>Carbs <strong>{show(dailyValues[2], ' g')}</strong></span>
            <span>Fat <strong>{show(dailyValues[3], ' g')}</strong></span>
          </div>
          {#if totalsView === 'remaining' && !summary.target}<small>Add a profile and weigh-in to estimate maintenance targets, or start a program with a confirmed prior.</small>{/if}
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
      {#if entries.length}
        <label><input type="checkbox" checked={allSelected(entries)} onchange={() => toggle(entries)} /> Select whole day</label>
        {#if selected.length}
          <div class="card" aria-label="Selected food actions">
            <p>{selected.length} selected</p>
            <label>Destination date and time <input type="datetime-local" bind:value={destination} /></label>
            <div class="selected-actions">
              <button disabled={transferring || !destination} onclick={() => transfer(false)}>Reassign</button>
              <button disabled={transferring || !destination} onclick={() => transfer(true)}>Copy</button>
              <button disabled={transferring} onclick={createRecipe}>Create recipe from items</button>
              <button disabled={transferring} onclick={removeSelected}>Remove</button>
            </div>
          </div>
        {/if}
      {/if}
      {#each groups as group (group.hour)}
        <section aria-label={`${group.hour}:00 food entries`} class="hour-block">
          <header class="card hour-header">
            <label><input type="checkbox" checked={allSelected(group.items)} onchange={() => toggle(group.items)} aria-label={`Select all entries at ${group.hour}:00`} /> <strong>{group.hour}:00</strong></label>
            <span>{Math.round(group.totals[0])} kcal · Protein {Math.round(group.totals[1])} g · Carbs {Math.round(group.totals[2])} g · Fat {Math.round(group.totals[3])} g</span>
          </header>
          <ul>
        {#each group.items as entry (entry.id)}
          <li class="card entry">
            <label><input type="checkbox" checked={selected.includes(entry.id)} onchange={() => toggle([entry])} aria-label={`Select ${entry.food_name} at ${new Date(entry.eaten_at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', timeZone: entry.time_zone })}`} /></label>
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
                <div class="selected-actions">
                  <a class="action" href={`/foods?date=${date}&replace=${encodeURIComponent(entry.id)}`}>Replace: search</a>
                  <a class="action" href={`/scan?date=${date}&replace=${encodeURIComponent(entry.id)}`}>Replace: barcode</a>
                  <a class="action" href={`/custom-food?date=${date}&replace=${encodeURIComponent(entry.id)}`}>Replace: label scan</a>
                </div>
                <PortionPicker portions={editPortions} bind:portionId={editPortion} bind:quantity={editQuantity} />
                <button class="action" type="submit">Save amount</button>
                <button class="quiet" type="button" onclick={() => editing = ''}>Cancel</button>
              </form>
            {/if}
          </li>
        {/each}
          </ul>
        </section>
      {/each}
    </section>
  {/if}
</main>
