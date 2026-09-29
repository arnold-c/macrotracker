<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import ProgressTabs from '$lib/ProgressTabs.svelte';
  import { api, localDay } from '$lib/api';

  interface WeighIn { id: string; measured_at: string; local_date: string; kg: number }
  interface Trend { date: string; kg: number }
  type Unit = 'kg' | 'lb';
  const poundsPerKg = 2.2046226218;
  const inUnit = (kg: number, unit: Unit) => unit === 'lb' ? kg * poundsPerKg : kg;
  let unit = $state<Unit>('kg');
  let weighIns = $state<WeighIn[]>([]);
  let trend = $state<Trend[]>([]);
  let day = $state('');
  let time = $state('12:00');
  let value = $state<number | undefined>();
  let error = $state('');
  let busy = $state(false);

  async function load() {
    const [measurements, points] = await Promise.all([
      api<WeighIn[]>('/weigh-ins'), api<Trend[]>('/weight-trend')
    ]);
    weighIns = measurements;
    trend = points;
  }
  onMount(() => {
    const now = new Date();
    day = localDay(now);
    time = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
    Promise.all([load(), api<{ weight_unit: Unit }>('/preferences')]).then(([, preference]) => {
      unit = preference.weight_unit;
    }).catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load weights'; });
  });

  async function changeUnit(newUnit: Unit) {
    try {
      await api<void>('/preferences', { method: 'PUT', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ weight_unit: newUnit }) });
      unit = newUnit;
      value = undefined;
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not save preference'; }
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
      await api('/weigh-ins', { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ measured_at: measured.toISOString(), local_date: day,
          time_zone: Intl.DateTimeFormat().resolvedOptions().timeZone,
          kg: unit === 'lb' ? value / poundsPerKg : value }) });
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

  let recent = $derived(trend.slice(-90));
  let min = $derived(recent.length ? Math.min(...recent.map((point) => point.kg)) - 1 : 0);
  let max = $derived(recent.length ? Math.max(...recent.map((point) => point.kg)) + 1 : 1);
  let line = $derived(recent.map((point, index) =>
    `${recent.length === 1 ? 150 : index * 300 / (recent.length - 1)},${120 - (point.kg - min) * 120 / (max - min)}`
  ).join(' '));
</script>

<svelte:head><title>Weight · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Weight" />
  <ProgressTabs current="weight" />
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  <form class="card" onsubmit={save}>
    <label>Unit <select value={unit} onchange={(event) => changeUnit(event.currentTarget.value as Unit)}>
      <option value="kg">kg</option><option value="lb">lb</option>
    </select></label>
    <label>Weight ({unit}) <input type="number" step="0.01" min="1" required bind:value={value} /></label>
    <label>Date <input type="date" required bind:value={day} /></label>
    <label>Time <input type="time" required bind:value={time} /></label>
    <button class="action" disabled={busy} type="submit">Save weigh-in</button>
  </form>
  <section aria-label="Weight trend">
    <h2>Trend · last 90 days</h2>
    {#if recent.length}
      <svg viewBox="0 0 300 120" role="img" aria-label="Weight trend over time" class="chart" preserveAspectRatio="none">
        <polyline fill="none" stroke="#2c633a" stroke-width="2" points={line} />
      </svg>
      <div class="chart-caption"><span>{recent[0].date}</span><span>{inUnit(recent.at(-1)!.kg, unit).toFixed(1)} {unit} · {recent.at(-1)!.date}</span></div>
    {:else}<p>Log a weigh-in to see your trend.</p>{/if}
  </section>
  <section aria-label="Recent weigh-ins">
    <h2>Weigh-ins</h2>
    <ul>{#each weighIns.slice(-30).reverse() as measurement (measurement.id)}
      <li class="card entry"><span>{measurement.local_date} · {inUnit(measurement.kg, unit).toFixed(1)} {unit}</span>
        <button class="quiet" aria-label={`Delete weigh-in from ${measurement.local_date}`} onclick={() => remove(measurement.id)}>Delete</button></li>
    {/each}</ul>
  </section>
</main>
