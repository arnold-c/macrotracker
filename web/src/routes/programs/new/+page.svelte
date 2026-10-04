<script lang="ts">
  import type { WeightUnit } from '$lib/progress/weigh-ins';
  import { json } from '$lib/api';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import { api, apiOptional, localDay } from '$lib/api';
  interface Goal {
    target_weight_kg: number | null;
    rate_kg_week: number | null;
    rate_percent_week: number | null;
    protein_g_kg: number;
    fat_g_kg: number;
  }
  interface Prior {
    mean: number;
    sd: number;
  }
  let rateKind = $state<'kg' | 'percent'>('percent');
  let rate = $state(-0.5);
  let weightUnit = $state<WeightUnit>('kg');
  let targetWeightKg = $state<number | null>(null);
  const poundsPerKg = 2.2046226218;
  let targetWeight = $derived(
    targetWeightKg === null
      ? undefined
      : targetWeightKg * (weightUnit === 'lb' ? poundsPerKg : 1),
  );
  let protein = $state(1.5);
  let fat = $state(0.8);
  let startedOn = $state(localDay(new Date()));
  let priorMean = $state<number | null>(null);
  let priorSd = $state<number | null>(null);
  let priorMessage = $state('');
  let error = $state('');
  let saving = $state(false);
  let loading = $state(true);
  let priorInterval = $derived(
    priorMean !== null && priorSd !== null
      ? `${Math.round(priorMean - 1.2815515655 * priorSd)}–${Math.round(priorMean + 1.2815515655 * priorSd)} kcal/day`
      : '—',
  );
  let suggestionVersion = 0;
  async function suggestPrior() {
    const version = ++suggestionVersion;
    priorMessage = '';
    try {
      const suggested = await api<Prior>(`/goal-prior?date=${startedOn}`);
      if (version !== suggestionVersion) return;
      priorMean = Math.round(suggested.mean);
      priorSd = Math.round(suggested.sd);
      priorMessage =
        'Formula suggestion loaded; edit either value before confirming.';
    } catch {
      if (version === suggestionVersion)
        priorMessage =
          'Save a profile and a weigh-in on or before the start date for a formula suggestion, or enter a prior manually.';
    }
  }
  onMount(() => {
    void Promise.all([
      api<{ weight_unit: WeightUnit }>('/preferences'),
      apiOptional<Goal>('/goal'),
    ])
      .then(([preferences, goal]) => {
        weightUnit = preferences.weight_unit;
        if (goal) {
          rateKind = goal.rate_percent_week === null ? 'kg' : 'percent';
          rate = goal.rate_percent_week ?? goal.rate_kg_week ?? 0;
          targetWeightKg = goal.target_weight_kg;
          protein = goal.protein_g_kg;
          fat = goal.fat_g_kg;
        }
        return suggestPrior();
      })
      .catch((cause) => {
        error =
          cause instanceof Error
            ? cause.message
            : 'Could not load program settings';
      })
      .finally(() => {
        loading = false;
      });
  });
  async function saveGoal(event: SubmitEvent) {
    event.preventDefault();
    error = '';
    saving = true;
    try {
      await api('/goal', {
        method: 'POST',
        ...json({
          rate_kg_week: rateKind === 'kg' ? rate : null,
          rate_percent_week: rateKind === 'percent' ? rate : null,
          protein_g_kg: protein,
          fat_g_kg: fat,
          target_weight_kg: targetWeightKg,
          started_on: startedOn,
          prior_mean: priorMean,
          prior_sd: priorSd,
        }),
      });
      await goto('/goals');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not save goal';
    } finally {
      saving = false;
    }
  }
</script>

<svelte:head><title>Start a new program · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Start a new program" />
  <a href="/goals">← Goals &amp; Programs</a>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if loading}<p>Loading program settings…</p>{/if}
  <form class="card" onsubmit={saveGoal}>
    <fieldset disabled={loading || saving}>
      <legend>New program</legend>
      <label
        >Program start date <input
          type="date"
          max={localDay(new Date())}
          required
          bind:value={startedOn}
          onchange={suggestPrior}
        /></label
      >
      <label
        >Target weight ({weightUnit})
        <input
          type="number"
          min="0.1"
          step="0.1"
          required
          value={targetWeight}
          oninput={(event) => {
            const value = event.currentTarget.valueAsNumber;
            targetWeightKg = Number.isFinite(value)
              ? value / (weightUnit === 'lb' ? poundsPerKg : 1)
              : null;
          }}
        /></label
      >
      <label
        >Rate unit <select bind:value={rateKind}>
          <option value="percent">% of body weight per week</option><option
            value="kg">kg per week</option
          >
        </select></label
      >
      <label
        >Weekly rate ({rateKind === 'kg' ? 'kg' : '%'})
        <input type="number" step="0.05" required bind:value={rate} /></label
      >
      <label
        >Protein (g/kg) <input
          type="number"
          min="0"
          step="0.1"
          required
          bind:value={protein}
        /></label
      >
      <label
        >Fat (g/kg) <input
          type="number"
          min="0"
          step="0.1"
          required
          bind:value={fat}
        /></label
      >
      <h3>Starting expenditure prior</h3>
      <button type="button" onclick={suggestPrior}>Suggest from profile</button>
      {#if priorMessage}<p>{priorMessage}</p>{/if}
      <label
        >Mean (kcal/day) <input
          type="number"
          min="1"
          step="1"
          required
          bind:value={priorMean}
        /></label
      >
      <label
        >Standard deviation (kcal/day) <input
          type="number"
          min="1"
          step="1"
          required
          bind:value={priorSd}
        /></label
      >
      <p>Starting 80% credible interval: {priorInterval}</p>
      <button class="action" type="submit"
        >{saving
          ? 'Starting program…'
          : 'Start new program (keep history)'}</button
      >
    </fieldset>
  </form>
</main>
