<script lang="ts">
  import { json } from '$lib/api';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import { api, localDay, deviceTimeZone } from '$lib/api';
  import type { WeightUnit as Unit } from '$lib/progress/weigh-ins';
  const poundsPerKg = 2.2046226218;
  let unit = $state<Unit>('kg');
  let day = $state('');
  let time = $state('12:00');
  let value = $state<number | undefined>();
  let error = $state('');
  let busy = $state(false);
  onMount(() => {
    const now = new Date();
    day = localDay(now);
    time = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
    api<{ weight_unit: Unit }>('/preferences')
      .then((p) => (unit = p.weight_unit))
      .catch(() => (error = 'Could not load unit preference'));
  });
  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!day || value === undefined || !Number.isFinite(value) || value <= 0)
      return;
    const [year, month, date] = day.split('-').map(Number);
    const [hour, minute] = time.split(':').map(Number);
    const measured = new Date(year, month - 1, date, hour, minute);
    if (localDay(measured) !== day) {
      error = 'Choose a valid local time for this day.';
      return;
    }
    busy = true;
    error = '';
    try {
      await api('/weigh-ins', {
        method: 'POST',
        ...json({
          measured_at: measured.toISOString(),
          local_date: day,
          time_zone: deviceTimeZone(),
          kg: unit === 'lb' ? value / poundsPerKg : value,
        }),
      });
      await goto('/weight');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not save weight';
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Add weigh-in · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Add weigh-in" />
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  <form class="card" onsubmit={save}>
    <label
      >Unit <select bind:value={unit}
        ><option value="kg">kg</option><option value="lb">lb</option></select
      ></label
    >
    <label
      >Weight ({unit})
      <input
        type="number"
        inputmode="decimal"
        step="0.01"
        min="1"
        required
        bind:value
      /></label
    >
    <label>Date <input type="date" required bind:value={day} /></label>
    <label>Time <input type="time" required bind:value={time} /></label>
    <button class="action" disabled={busy} type="submit">Save weigh-in</button>
  </form>
</main>
