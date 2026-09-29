<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import { api, apiOptional, localDay } from '$lib/api';
  import { weekOf, type WeekStart } from '$lib/diary-calendar';

  interface Profile { formula_sex: 'male' | 'female'; birth_date: string; height_cm: number; activity_factor: number }
  interface Goal { rate_kg_week: number | null; rate_percent_week: number | null; protein_g_kg: number; fat_g_kg: number; started_on: string; prior_mean: number | null; prior_sd: number | null }
  interface Prior { mean: number; sd: number; lower80: number; upper80: number }
  interface Target { week_start: string; calories: number; protein_g: number; fat_g: number; carbohydrate_g: number }
  let profile = $state<Profile>({ formula_sex: 'female', birth_date: '', height_cm: 170, activity_factor: 1.4 });
  let rateKind = $state<'kg' | 'percent'>('percent');
  let rate = $state(-0.5);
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
    void api<{ week_start: WeekStart }>('/preferences')
      .then((saved) => monday = weekOf(localDay(today), saved.week_start)[0])
      .catch(() => error = 'Could not load check-in day');
    Promise.all([apiOptional<Profile>('/profile'), apiOptional<Goal>('/goal'), apiOptional<Target>(`/targets/${localDay(today)}`)])
      .then(([savedProfile, savedGoal, savedTarget]) => {
        if (savedProfile) { profile = savedProfile; hasProfile = true; }
        if (savedGoal) {
          rateKind = savedGoal.rate_percent_week === null ? 'kg' : 'percent';
          rate = savedGoal.rate_percent_week ?? savedGoal.rate_kg_week ?? 0;
          protein = savedGoal.protein_g_kg;
          fat = savedGoal.fat_g_kg;
          hasGoal = true;
        }
        target = savedTarget;
        void suggestPrior();
      }).catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load settings'; });
  });

  async function saveProfile(event: SubmitEvent) {
    event.preventDefault(); error = ''; message = '';
    try {
      await api<void>('/profile', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify(profile) });
      hasProfile = true; message = 'Profile saved.';
      await suggestPrior();
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not save profile'; }
  }

  async function saveGoal(event: SubmitEvent) {
    event.preventDefault(); error = ''; message = '';
    try {
      await api('/goal', { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ rate_kg_week: rateKind === 'kg' ? rate : null,
          rate_percent_week: rateKind === 'percent' ? rate : null,
          protein_g_kg: protein, fat_g_kg: fat,
          started_on: startedOn, prior_mean: priorMean, prior_sd: priorSd }) });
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

<svelte:head><title>Goals · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Goals & check-ins" />
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  <form class="card" onsubmit={saveProfile}>
    <h2>Profile</h2>
    <p>These fields seed a cold-start expenditure estimate. You can revise them later.</p>
    <label>Formula sex <select bind:value={profile.formula_sex}>
      <option value="female">Female coefficient</option><option value="male">Male coefficient</option>
    </select></label>
    <label>Birth date <input type="date" required bind:value={profile.birth_date} /></label>
    <label>Height (cm) <input type="number" min="50" max="250" step="0.1" required bind:value={profile.height_cm} /></label>
    <label>Activity factor <input type="number" min="1" max="3" step="0.05" required bind:value={profile.activity_factor} /></label>
    <button class="action" type="submit">Save profile</button>
  </form>
  <form class="card" onsubmit={saveGoal}>
    <h2>Start a new program</h2>
    <p>Starting a new program closes the current one on the previous day and resets inference only from the selected start date. Earlier estimates, programs and check-ins remain available in <a href="/programs">program dashboards</a> and the main reports. The start must be after the current program’s start. Use a negative weekly rate for weight loss, 0 for maintenance, or positive for gain.</p>
    <label>Program start date <input type="date" max={localDay(new Date())} required bind:value={startedOn} onchange={suggestPrior} /></label>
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
</main>
