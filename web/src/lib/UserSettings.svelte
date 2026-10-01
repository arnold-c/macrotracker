<script lang="ts">
  import { onMount } from 'svelte';
  import AccountSettings from './AccountSettings.svelte';
  import { api, apiOptional } from './api';
  import type { WeekStart } from './diary-calendar';
  interface Profile { formula_sex: 'male' | 'female'; birth_date: string; height_cm: number; activity_factor: number }
  let profile = $state<Profile>({ formula_sex: 'female', birth_date: '', height_cm: 170, activity_factor: 1.4 });
  let weekStart = $state<WeekStart>('monday');
  let loading = $state(true);
  let loaded = $state(false);
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  onMount(() => {
    void Promise.all([apiOptional<Profile>('/profile'), api<{ week_start: WeekStart }>('/preferences')])
      .then(([savedProfile, preferences]) => {
        if (savedProfile) profile = savedProfile;
        weekStart = preferences.week_start;
        loaded = true;
      }).catch(() => error = 'Could not load user settings. Reload before saving.')
      .finally(() => loading = false);
  });
  async function saveProfile(event: SubmitEvent) {
    event.preventDefault();
    if (!loaded || busy) return;
    busy = true; error = ''; message = '';
    try {
      await api('/profile', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify(profile) });
      message = 'Profile saved. Existing program priors are unchanged.';
    } catch { error = 'Could not save profile'; }
    finally { busy = false; }
  }
  async function saveWeekStart() {
    if (!loaded || busy) return;
    busy = true; error = ''; message = '';
    try {
      const preferences = await api<{ weight_unit: string }>('/preferences');
      await api('/preferences', { method: 'PUT', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ weight_unit: preferences.weight_unit, week_start: weekStart }) });
      message = 'Week preference saved.';
    } catch { error = 'Could not save week preference'; }
    finally { busy = false; }
  }
</script>
<AccountSettings />
{#if error}<p role="alert" class="error">{error}</p>{/if}
{#if message}<p role="status">{message}</p>{/if}
{#if loading}<p>Loading user settings…</p>{:else}
  <form class="card" onsubmit={saveProfile}>
    <h2>User profile</h2>
    <p>These fields seed expenditure estimates and suggestions for new programs. Existing frozen program priors do not change when you edit your profile.</p>
    <label>Formula sex <select bind:value={profile.formula_sex}>
      <option value="female">Female coefficient</option><option value="male">Male coefficient</option>
    </select></label>
    <label>Birth date <input type="date" required bind:value={profile.birth_date} /></label>
    <label>Height (cm) <input type="number" min="50" max="250" step="0.1" required bind:value={profile.height_cm} /></label>
    <label>Activity factor <input type="number" min="1" max="3" step="0.05" required bind:value={profile.activity_factor} /></label>
    <button class="action" type="submit" disabled={busy || !loaded}>Save profile</button>
  </form>
  <section class="card" aria-label="Week preferences">
    <h2>Diary & program week</h2>
    <label>First day of week <select bind:value={weekStart}>
      <option value="monday">Monday</option><option value="sunday">Sunday</option>
    </select></label>
    <p>Also sets the program check-in day. Existing check-ins remain in history.</p>
    <button disabled={busy || !loaded} onclick={saveWeekStart}>Save week preference</button>
  </section>
{/if}
