<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import ProgressTabs from '$lib/ProgressTabs.svelte';
  import TimeChart from '$lib/TimeChart.svelte';
  import { api, localDay } from '$lib/api';
  import { weightTrendLines } from '$lib/weight-trend-lines';
  import { reportColors } from '$lib/report-colors';

  interface WeighIn { id: string; measured_at: string; local_date: string; kg: number }
  interface Trend { date: string; kg: number }
  type Unit = 'kg' | 'lb';
  const poundsPerKg = 2.2046226218;
  const inUnit = (kg: number, unit: Unit) => unit === 'lb' ? kg * poundsPerKg : kg;
  let unit = $state<Unit>('kg');
  let weighIns = $state<WeighIn[]>([]);
  let trend = $state<Trend[]>([]);
  let editing = $state<string | null>(null);
  let day = $state('');
  let time = $state('12:00');
  let value = $state<number | undefined>();
  let error = $state('');
  let busy = $state(false);

  async function load() {
    const [measurements, points] = await Promise.all([
      api<WeighIn[]>('/weigh-ins'), api<Trend[]>(`/weight-trend?date=${localDay(new Date())}`)
    ]);
    weighIns = measurements;
    trend = points;
  }
  onMount(() => {
    Promise.all([load(), api<{ weight_unit: Unit }>('/preferences')]).then(([, preference]) => {
      unit = preference.weight_unit;
    }).catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load weights'; });
  });

  async function changeUnit(newUnit: Unit) {
    try {
      await api<void>('/preferences', { method: 'PUT', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ weight_unit: newUnit }) });
      unit = newUnit;
      if (editing) value = inUnit(weighIns.find(w => w.id === editing)!.kg, newUnit);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not save preference'; }
  }

  function editWeight(measurement: WeighIn) {
    editing = measurement.id;
    day = measurement.local_date;
    const measured = new Date(measurement.measured_at);
    time = `${String(measured.getHours()).padStart(2, '0')}:${String(measured.getMinutes()).padStart(2, '0')}`;
    value = inUnit(measurement.kg, unit);
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!day || value === undefined || !Number.isFinite(value) || value <= 0) return;
    const [year, month, date] = day.split('-').map(Number);
    const [hour, minute] = time.split(':').map(Number);
    const measured = new Date(year, month - 1, date, hour, minute);
    if (localDay(measured) !== day) { error = 'Choose a valid local time for this day.'; return; }
    busy = true;
    error = '';
    try {
      await api(`/weigh-ins/${editing}`, { method: 'PUT', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ measured_at: measured.toISOString(), local_date: day,
          time_zone: Intl.DateTimeFormat().resolvedOptions().timeZone,
          kg: unit === 'lb' ? value / poundsPerKg : value }) });
      editing = null;
      value = undefined;
      await load();
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not save weight'; }
    finally { busy = false; }
  }

  async function remove(id: string) {
    if (!confirm('Delete this weigh-in?')) return;
    try { await api<void>(`/weigh-ins/${id}`, { method: 'DELETE' }); await load(); }
    catch (cause) { error = cause instanceof Error ? cause.message : 'Could not delete weight'; }
  }

  let trendLines = $derived(weightTrendLines(
    trend.map(p => ({ date: p.date, value: inUnit(p.kg, unit) })),
    weighIns.map(p => p.local_date)
  ));
  let chartSeries = $derived([
    { label: 'Scale weight', color: '#607f99', background: true, points: weighIns.map(p => ({ date: p.local_date, value: inUnit(p.kg, unit) })) },
    { label: 'Weight trend (10+ weigh-in days / 14)', color: reportColors.weight, points: trendLines.solid },
    { label: 'Weight trend (sparse weigh-ins)', color: reportColors.weight, dashed: true, points: trendLines.sparse }
  ]);
</script>

<svelte:head><title>Weight · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Weight" />
  <ProgressTabs current="weight" />
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if editing}<form class="card" onsubmit={save}>
    <label>Unit <select value={unit} onchange={(event) => changeUnit(event.currentTarget.value as Unit)}>
      <option value="kg">kg</option><option value="lb">lb</option>
    </select></label>
    <label>Weight ({unit}) <input type="number" step="0.01" min="1" required bind:value={value} /></label>
    <label>Date <input type="date" required bind:value={day} /></label>
    <label>Time <input type="time" required bind:value={time} /></label>
    <button class="action" disabled={busy} type="submit">Save changes</button>
    <button type="button" onclick={() => editing = null}>Cancel</button>
  </form>{/if}
  <section aria-label="Weight trend">
    <h2>Weight over time</h2>
    <p>The trend is dotted when more than four of the previous 14 days have no weigh-in. It is still estimated from the available data.</p>
    {#if trend.length}
      <TimeChart series={chartSeries} {unit} />
    {:else}<p>Log a weigh-in to see your trend.</p>{/if}
  </section>
  <section aria-label="Recent weigh-ins">
    <h2>Weigh-ins</h2>
    <ul>{#each weighIns.slice(-30).reverse() as measurement (measurement.id)}
      <li class="card entry"><span>{measurement.local_date} · {inUnit(measurement.kg, unit).toFixed(1)} {unit}</span>
        <button class="quiet" aria-label={`Edit weigh-in from ${measurement.local_date}`} onclick={() => editWeight(measurement)}>Edit</button>
        <button class="quiet" aria-label={`Delete weigh-in from ${measurement.local_date}`} onclick={() => remove(measurement.id)}>Delete</button></li>
    {/each}</ul>
  </section>
</main>
