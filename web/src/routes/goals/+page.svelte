<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from '$lib/AppHeader.svelte';
  import { api, apiOptional, localDay } from '$lib/api';

  interface Profile { formula_sex: 'male' | 'female'; birth_date: string; height_cm: number; activity_factor: number }
  interface Goal { rate_kg_week: number | null; rate_percent_week: number | null; protein_g_kg: number; fat_g_kg: number }
  interface Target { week_start: string; calories: number; protein_g: number; fat_g: number; carbohydrate_g: number }
  let profile = $state<Profile>({ formula_sex: 'female', birth_date: '', height_cm: 170, activity_factor: 1.4 });
  let rateKind = $state<'kg' | 'percent'>('percent');
  let rate = $state(-0.5);
  let protein = $state(1.5);
  let fat = $state(0.8);
  let monday = $state('');
  let target = $state<Target | null>(null);
  let hasProfile = $state(false);
  let hasGoal = $state(false);
  let error = $state('');
  let message = $state('');

  onMount(() => {
    const today = new Date();
    const mondayDate = new Date(today.getFullYear(), today.getMonth(), today.getDate() - (today.getDay() + 6) % 7);
    monday = localDay(mondayDate);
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
      }).catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load settings'; });
  });

  async function saveProfile(event: SubmitEvent) {
    event.preventDefault(); error = ''; message = '';
    try {
      await api<void>('/profile', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify(profile) });
      hasProfile = true; message = 'Profile saved.';
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not save profile'; }
  }

  async function saveGoal(event: SubmitEvent) {
    event.preventDefault(); error = ''; message = '';
    try {
      await api('/goal', { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ rate_kg_week: rateKind === 'kg' ? rate : null,
          rate_percent_week: rateKind === 'percent' ? rate : null,
          protein_g_kg: protein, fat_g_kg: fat }) });
      hasGoal = true; message = 'Goal saved. Check in to calculate new targets.';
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
    <h2>Weight goal</h2>
    <p>Use a negative weekly rate for weight loss, 0 for maintenance, or positive for gain.</p>
    <label>Rate unit <select bind:value={rateKind}>
      <option value="percent">% of body weight per week</option><option value="kg">kg per week</option>
    </select></label>
    <label>Weekly rate ({rateKind === 'kg' ? 'kg' : '%'}) <input type="number" step="0.05" required bind:value={rate} /></label>
    <label>Protein (g/kg) <input type="number" min="0" step="0.1" required bind:value={protein} /></label>
    <label>Fat (g/kg) <input type="number" min="0" step="0.1" required bind:value={fat} /></label>
    <button class="action" type="submit">Save goal</button>
  </form>
  <section class="card">
    <h2>Weekly check-in · {monday}</h2>
    <p>Uses your weigh-ins and complete food logs through Sunday. A recent weigh-in, profile and goal are required.</p>
    <button class="action" disabled={!hasProfile || !hasGoal || !monday} onclick={checkIn}>Calculate this week's targets</button>
    {#if target}
      <p>Week of {target.week_start}: <strong>{Math.round(target.calories)} kcal/day</strong></p>
      <p>Protein {Math.round(target.protein_g)} g · Carbs {Math.round(target.carbohydrate_g)} g · Fat {Math.round(target.fat_g)} g</p>
    {/if}
  </section>
</main>
