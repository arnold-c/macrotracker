<script lang="ts">
  import { reportChartOptions } from '$lib/progress/progress-chart-view';
  const chartOptions = reportChartOptions();
  import { reportQuery } from '$lib/api';
  import { json } from '$lib/api';
  import EditDeleteAction from '$lib/ui/EditDeleteAction.svelte';
  import { onMount } from 'svelte';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import ProgressTabs from '$lib/progress/ProgressTabs.svelte';
  import TimeChart from '$lib/progress/charts/TimeChart.svelte';
  import { api, localDay, deviceTimeZone } from '$lib/api';
  import { weightTrendLines } from '$lib/progress/weight-trend-lines';
  import { reportColors } from '$lib/progress/report-colors';
  import WeightPeriodSummary from '$lib/progress/WeightPeriodSummary.svelte';
  import {
    loadProgramTimeline,
    type ProgramReport,
  } from '$lib/progress/progress-summary';
  import type { WeekStart } from '$lib/diary/diary-calendar';
  import type { DatePeriod } from '$lib/progress/charts/chart-ranges';
  let displayed = $state<DatePeriod | null>(null);
  let programs = $state<ProgramReport['summary'][]>([]);
  let programError = $state('');
  let weekStart = $state<WeekStart>('monday');

  import type {
    WeighIn,
    TrendPoint as Trend,
    WeightUnit as Unit,
  } from '$lib/progress/weigh-ins';
  const poundsPerKg = 2.2046226218;
  const inUnit = (kg: number, unit: Unit) =>
    unit === 'lb' ? kg * poundsPerKg : kg;
  const formatWeight = (kg: number | null, signed = false) => {
    if (kg === null) return 'Unknown';
    const value = inUnit(kg, unit);
    return `${signed && value > 0 ? '+' : ''}${value.toFixed(1)} ${unit}`;
  };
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
    const today = localDay(new Date());
    const timeline = loadProgramTimeline(today);
    void timeline.then((value) => { programs = value; })
      .catch(() => { programError = 'Program spans unavailable'; });
    const [measurements, points] = await Promise.all([
      api<WeighIn[]>('/weigh-ins'),
      api<Trend[]>(`/weight-trend${reportQuery({ date: today }, today)}`),
    ]);
    weighIns = measurements;
    trend = points;
  }
  onMount(() => {
    Promise.all([
      load(),
      api<{ weight_unit: Unit; week_start: WeekStart }>('/preferences'),
    ])
      .then(([, preference]) => {
        unit = preference.weight_unit;
        weekStart = preference.week_start;
      })
      .catch((cause) => {
        error =
          cause instanceof Error ? cause.message : 'Could not load weights';
      });
  });

  async function changeUnit(newUnit: Unit) {
    const previousUnit = unit;
    try {
      await api<void>('/preferences', {
        method: 'PUT',
        ...json({ weight_unit: newUnit }),
      });
      if (editing && value !== undefined)
        value = inUnit(
          previousUnit === 'lb' ? value / poundsPerKg : value,
          newUnit,
        );
      unit = newUnit;
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not save preference';
    }
  }

  function editWeight(measurement: WeighIn) {
    editing = measurement.id;
    day = measurement.local_date;
    const measured = new Date(measurement.measured_at);
    time = `${String(measured.getHours()).padStart(2, '0')}:${String(measured.getMinutes()).padStart(2, '0')}`;
    value = inUnit(measurement.kg, unit);
  }

  async function save(event: SubmitEvent, id: string) {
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
      await api(`/weigh-ins/${id}`, {
        method: 'PUT',
        ...json({
          measured_at: measured.toISOString(),
          local_date: day,
          time_zone: deviceTimeZone(),
          kg: unit === 'lb' ? value / poundsPerKg : value,
        }),
      });
      editing = null;
      value = undefined;
      await load();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not save weight';
    } finally {
      busy = false;
    }
  }

  async function remove(id: string) {
    if (!confirm('Delete this weigh-in?')) return;
    try {
      await api<void>(`/weigh-ins/${id}`, { method: 'DELETE' });
      await load();
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not delete weight';
    }
  }

  let trendLines = $derived(
    weightTrendLines(
      trend.map((p) => ({ date: p.date, value: inUnit(p.kg, unit) })),
      weighIns.map((p) => p.local_date),
    ),
  );
  let chartSeries = $derived([
    {
      label: 'Scale weight',
      color: reportColors.scale,
      background: true,
      markers: true,
      points: weighIns.map((p) => ({
        date: p.local_date,
        value: inUnit(p.kg, unit),
      })),
    },
    {
      label: 'Weight trend (10+ weigh-in days / 14)',
      hoverLabel: 'Weight trend',
      color: reportColors.weight,
      estimate: true,
      points: trendLines.solid,
    },
    {
      label: 'Weight trend (sparse weigh-ins)',
      hoverLabel: 'Weight trend',
      color: reportColors.weight,
      estimate: true,
      dashed: true,
      points: trendLines.sparse,
    },
  ]);
</script>

<svelte:head><title>Weight · Macro Tracker</title></svelte:head>
<main>
  <AppHeader title="Weight" />
  <ProgressTabs current="weight" />
  {#if error && !editing}<p role="alert" class="error">{error}</p>{/if}
  <section aria-label="Weight trend">
    <h2>Weight over time</h2>
    {#if trend.length}
      <TimeChart
        {...chartOptions}
        series={chartSeries}
        {unit}
        {programs}
        {programError}
        bind:visiblePeriod={displayed}
      />
    {:else}<p>Log a weigh-in to see your trend.</p>{/if}
    <details class="chart-notes">
      <summary>About this chart</summary>
      <p>
        The trend is dashed when more than four of the previous 14 days have no
        weigh-in. It is still estimated from the available data.
      </p>
    </details>
  </section>
  {#if trend.length && displayed}<WeightPeriodSummary
      scale={weighIns.map((p) => ({ date: p.local_date, kg: p.kg }))}
      {trend}
      period={displayed}
      format={formatWeight}
      {weekStart}
    />{/if}
  <section aria-label="Recent weigh-ins">
    <h2>Weigh-ins</h2>
    <ul>
      {#each weighIns.slice(-30).reverse() as measurement (measurement.id)}
        <li class="card entry">
          <span
            >{measurement.local_date} · {inUnit(measurement.kg, unit).toFixed(
              1,
            )}
            {unit}</span
          >
          {#if editing === measurement.id}
            <form
              class="edit-form"
              onsubmit={(event) => save(event, measurement.id)}
            >
              {#if error}<p role="alert" class="error">{error}</p>{/if}
              <label
                >Unit <select
                  value={unit}
                  onchange={(event) =>
                    changeUnit(event.currentTarget.value as Unit)}
                >
                  <option value="kg">kg</option><option value="lb">lb</option>
                </select></label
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
              <label>Date <input type="date" required bind:value={day} /></label
              >
              <label
                >Time <input type="time" required bind:value={time} /></label
              >
              <button class="action" disabled={busy} type="submit"
                >Save changes</button
              >
              <button
                type="button"
                disabled={busy}
                onclick={() => {
                  editing = null;
                  error = '';
                }}>Cancel</button
              >
            </form>
          {:else}
            <EditDeleteAction
              kind="edit"
              ariaLabel={`Edit weigh-in from ${measurement.local_date}`}
              disabled={busy}
              onclick={() => {
                error = '';
                editWeight(measurement);
              }}
            />
            <EditDeleteAction
              kind="delete"
              label="Delete"
              ariaLabel={`Delete weigh-in from ${measurement.local_date}`}
              disabled={busy}
              onclick={() => remove(measurement.id)}
            />
          {/if}
        </li>
      {/each}
    </ul>
  </section>
</main>
