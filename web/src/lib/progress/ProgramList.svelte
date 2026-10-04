<script lang="ts">
  import { api, localDay } from '../api';
  import { programLabel, type ProgramSummary } from './programs';
  import DeleteProgram from './DeleteProgram.svelte';
  let {
    refresh = 0,
    onChanged = () => {},
  }: { refresh?: number; onChanged?: () => void | Promise<void> } = $props();
  let version = $state(0);
  async function deleted() {
    version++;
    await onChanged();
  }
  let programs = $state<ProgramSummary[]>([]);
  let loading = $state(true);
  let error = $state('');
  $effect(() => {
    refresh;
    version;
    let active = true;
    loading = true;
    error = '';
    void api<ProgramSummary[]>(`/programs?date=${localDay(new Date())}`)
      .then((result) => {
        if (active) programs = result.reverse();
      })
      .catch((cause) => {
        if (active)
          error =
            cause instanceof Error ? cause.message : 'Could not load programs';
      })
      .finally(() => {
        if (active) loading = false;
      });
    return () => {
      active = false;
    };
  });
  const show = (value: number | null, unit: string) =>
    value === null ? 'Unknown' : `${Number(value.toFixed(1))} ${unit}`;
</script>

<section aria-label="Program history">
  <h2>Programs</h2>
  <p>
    Each program resets inference only from its start date. Earlier estimates
    remain in the main reports and in these program dashboards.
  </p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p>Loading programs…</p>{:else if !programs.length}<p>
      Log food or a weigh-in to begin your default maintenance program.
    </p>{/if}
  {#each programs as program (program.id)}
    <article class="card" style="margin-top:1rem">
      <h3>
        <a href={`/programs/${encodeURIComponent(program.id)}`}
          >{programLabel(program)}</a
        >
      </h3>
      <p>
        {program.started_on} – {program.ended_on ??
          `ongoing (${program.report_end})`} · {program.duration_days} days
      </p>
      <p>
        Trend weight: {show(program.starting_weight_kg, 'kg')} → {show(
          program.ending_weight_kg,
          'kg',
        )} · change {show(program.weight_change_kg, 'kg')}
      </p>
      <p>
        Expenditure: {show(program.starting_expenditure, 'kcal/day')} → {show(
          program.ending_expenditure,
          'kcal/day',
        )}
      </p>
      <a href={`/programs/${encodeURIComponent(program.id)}`}
        >View program dashboard</a
      >
      <DeleteProgram
        id={program.id}
        label={programLabel(program)}
        onDeleted={deleted}
      />
      {#if program.id === 'default'}<small
          >The default program automatically covers history without an explicit
          program and cannot be deleted.</small
        >{/if}
    </article>
  {/each}
</section>
