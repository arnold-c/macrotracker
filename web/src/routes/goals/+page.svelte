<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import ProgramList from '$lib/ProgramList.svelte';
  let programsVersion = $state(0);
  import { api, apiOptional, localDay } from '$lib/api';
  import { weekOf, type WeekStart } from '$lib/diary-calendar';

  interface Profile { formula_sex: 'male' | 'female'; birth_date: string; height_cm: number; activity_factor: number }
  interface Goal {
    target_weight_kg: number | null;
    rate_kg_week: number | null;
    rate_percent_week: number | null;
    protein_g_kg: number;
    fat_g_kg: number;
    // A pending imported configuration has no dates until recorded coverage.
    started_on: string | null;
    prior_mean: number | null;
    prior_sd: number | null;
  }
  interface Prior { mean: number; sd: number; lower80: number; upper80: number }
  interface Target { week_start: string; calories: number; protein_g: number; fat_g: number; carbohydrate_g: number }
  let rateKind = $state<'kg' | 'percent'>('percent');
  let rate = $state(-0.5);
  let weightUnit = $state<'kg' | 'lb'>('kg');
  let targetWeightKg = $state<number | null>(null);
  const poundsPerKg = 2.2046226218;
  let targetWeight = $derived(targetWeightKg === null ? undefined : targetWeightKg * (weightUnit === 'lb' ? poundsPerKg : 1));
  let protein = $state(1.5);
  let fat = $state(0.8);
  let monday = $state('');
  let startedOn = $state(localDay(new Date()));
  let priorMean = $state<number | null>(null);
  let priorSd = $state<number | null>(null);
  let priorMessage = $state('');
  let priorInterval = $derived(priorMean !== null && priorSd !== null
    ? `${Math.round(priorMean - 1.2815515655 * priorSd)}–${Math.round(priorMean + 1.2815515655 * priorSd)} kcal/day` : '—');

  async function suggestPrior() {
    priorMessage = '';
    try {
      const suggested = await api<Prior>(`/goal-prior?date=${startedOn}`);
      priorMean = Math.round(suggested.mean);
      priorSd = Math.round(suggested.sd);
      priorMessage = 'Formula suggestion loaded; edit either value before confirming.';
    } catch {
      priorMessage = 'Save a profile and a weigh-in on or before the start date for a formula suggestion, or enter a prior manually.';
    }
  }
  let target = $state<Target | null>(null);
  let hasProfile = $state(false);
  let hasGoal = $state(false);
  let error = $state('');
  let message = $state('');

  onMount(() => {
    const today = new Date();
    void api<{ week_start: WeekStart; weight_unit: 'kg' | 'lb' }>('/preferences')
      .then((saved) => { monday = weekOf(localDay(today), saved.week_start)[0]; weightUnit = saved.weight_unit; })
      .catch(() => error = 'Could not load check-in day');
    void loadGoalState().then(() => suggestPrior());
  });

  async function loadGoalState() {
    return Promise.all([apiOptional<Profile>('/profile'), apiOptional<Goal>('/goal'), apiOptional<Target>(`/targets/${localDay(new Date())}`)])
      .then(([savedProfile, savedGoal, savedTarget]) => {
        hasProfile = savedProfile !== null;
        hasGoal = savedGoal !== null;
        if (savedGoal) {
          rateKind = savedGoal.rate_percent_week === null ? 'kg' : 'percent';
          rate = savedGoal.rate_percent_week ?? savedGoal.rate_kg_week ?? 0;
          targetWeightKg = savedGoal.target_weight_kg;
          protein = savedGoal.protein_g_kg;
          fat = savedGoal.fat_g_kg;
        }
        target = savedTarget;
      }).catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load goals and targets'; });
  }

  async function programDeleted() {
    error = '';
    message = 'Program deleted. Food and weight logs are unchanged; the preceding or default program now covers its interval.';
    await loadGoalState();
  }

  async function saveGoal(event: SubmitEvent) {
    event.preventDefault(); error = ''; message = '';
    try {
      await api('/goal', { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ rate_kg_week: rateKind === 'kg' ? rate : null,
          rate_percent_week: rateKind === 'percent' ? rate : null,
          protein_g_kg: protein, fat_g_kg: fat, target_weight_kg: targetWeightKg,
          started_on: startedOn, prior_mean: priorMean, prior_sd: priorSd }) });
      programsVersion++;
      await loadGoalState();
      hasGoal = true; message = 'New program started. Inference resets from its start date; earlier programs and estimates remain available in Progress Reports. Diary targets use this program’s estimate until check-in.';
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not save goal'; }
  }

  async function checkIn() {
    error = ''; message = '';
    try {
      target = await api<Target>(`/check-ins/${monday}`, { method: 'POST' });
      message = 'Weekly targets updated.';
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Check-in needs a recent weigh-in and profile'; }
  }
</script>

<svelte:head><title>Goals & Programs · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Goals & Programs" />
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  <p><a href="/settings/user">Edit your user profile and first day of the week in Settings → User.</a></p>
  <form class="card" onsubmit={saveGoal}>
    <h2>Start a new program</h2>
    <p>Starting a new program closes the current one on the previous day and resets inference only from the selected start date. Earlier estimates, programs and check-ins remain available in <a href="#programs">program dashboards</a> and the main reports. The start must be after the current program’s start. Use a negative weekly rate for weight loss, 0 for maintenance, or positive for gain.</p>
    <label>Program start date <input type="date" max={localDay(new Date())} required bind:value={startedOn} onchange={suggestPrior} /></label>
    <label>Target weight ({weightUnit}) <input type="number" min="0.1" step="0.1" required value={targetWeight} oninput={(event) => { const value = event.currentTarget.valueAsNumber; targetWeightKg = Number.isFinite(value) ? value / (weightUnit === 'lb' ? poundsPerKg : 1) : null; }} /></label>
    <label>Rate unit <select bind:value={rateKind}>
      <option value="percent">% of body weight per week</option><option value="kg">kg per week</option>
    </select></label>
    <label>Weekly rate ({rateKind === 'kg' ? 'kg' : '%'}) <input type="number" step="0.05" required bind:value={rate} /></label>
    <label>Protein (g/kg) <input type="number" min="0" step="0.1" required bind:value={protein} /></label>
    <label>Fat (g/kg) <input type="number" min="0" step="0.1" required bind:value={fat} /></label>
    <h3>Starting expenditure prior</h3>
    <p>Normal distribution; formula suggestion uses your profile and most recent weigh-in on or before the start date. Your choices are saved with this program.</p>
    <button type="button" onclick={suggestPrior}>Suggest from profile</button>
    {#if priorMessage}<p>{priorMessage}</p>{/if}
    <label>Mean (kcal/day) <input type="number" min="1" step="1" required bind:value={priorMean} /></label>
    <label>Standard deviation (kcal/day) <input type="number" min="1" step="1" required bind:value={priorSd} /></label>
    <p>Starting 80% credible interval: {priorInterval}</p>
    <button class="action" type="submit">Start new program (keep history)</button>
  </form>
  <section class="card">
    <h2>Weekly check-in · {monday}</h2>
    <p>Uses the program's latest inferred expenditure through the day before check-in. A recent weigh-in and active program are required.</p>
    <button class="action" disabled={!hasProfile || !hasGoal || !monday} onclick={checkIn}>Calculate this week's targets</button>
    {#if target}
      <p>Week of {target.week_start}: <strong>{Math.round(target.calories)} kcal/day</strong></p>
      <p>Protein {Math.round(target.protein_g)} g · Carbs {Math.round(target.carbohydrate_g)} g · Fat {Math.round(target.fat_g)} g</p>
    {/if}
  </section>
  <div id="programs"><ProgramList refresh={programsVersion} onChanged={programDeleted} /></div>
</main>
