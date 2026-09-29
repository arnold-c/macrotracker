<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import ProgressTabs from '$lib/ProgressTabs.svelte';
  import { api, localDay } from '$lib/api';
  import { programLabel, type ProgramSummary } from '$lib/programs';
  let programs = $state<ProgramSummary[]>([]);
  let loading = $state(true);
  let error = $state('');
  onMount(() => { void api<ProgramSummary[]>(`/programs?date=${localDay(new Date())}`)
    .then((result) => programs = result.reverse()).catch((cause) => error = cause.message)
    .finally(() => loading = false); });
  const show = (value: number | null, unit: string) => value === null ? 'Unknown' : `${Number(value.toFixed(1))} ${unit}`;
</script>
<svelte:head><title>Programs · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Programs" />
  <ProgressTabs current="programs" />
  <p>Each program resets inference only from its start date. Earlier estimates remain in the main reports and in these program dashboards.</p>
  <a class="action" href="/goals">Start a new program</a>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p>Loading programs…</p>{:else if !programs.length}<p>Log food or a weigh-in to begin your default maintenance program.</p>{/if}
  {#each programs as program (program.id)}
    <a class="card" style="display:block; margin-top:1rem" href={`/programs/${encodeURIComponent(program.id)}`}>
      <h2>{programLabel(program)}</h2>
      <p>{program.started_on} – {program.ended_on ?? `ongoing (${program.report_end})`} · {program.duration_days} days</p>
      <p>Trend weight: {show(program.starting_weight_kg,'kg')} → {show(program.ending_weight_kg,'kg')} · change {show(program.weight_change_kg,'kg')}</p>
      <p>Expenditure: {show(program.starting_expenditure,'kcal/day')} → {show(program.ending_expenditure,'kcal/day')}</p>
    </a>
  {/each}
</main>
