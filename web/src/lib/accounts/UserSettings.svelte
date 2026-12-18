<script lang="ts">
  import { json } from '$lib/api';
  import { onMount } from 'svelte';
  import AccountSettings from './AccountSettings.svelte';
  import ThemeSettings from '../ui/ThemeSettings.svelte';
  import { api, apiOptional } from '../api';
  import type { WeekStart } from '../diary/diary-calendar';
  import { diaryHourLabel, type DiaryHourPreferences } from '../diary/diary-hours';
  const hours = Array.from({ length: 24 }, (_, hour) => hour);
  interface Profile {
    formula_sex: 'male' | 'female';
    birth_date: string;
    height_cm: number;
    activity_factor: number;
  }
  let profile = $state<Profile>({
    formula_sex: 'female',
    birth_date: '',
    height_cm: 170,
    activity_factor: 1.4,
  });
  let weekStart = $state<WeekStart>('monday');
  let showAllHours = $state(false);
  let mobileHours = $state(false);
  let startHour = $state(0);
  let endHour = $state(23);
  let loading = $state(true);
  let loaded = $state(false);
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  onMount(() => {
    void Promise.all([
      apiOptional<Profile>('/profile'),
      api<DiaryHourPreferences & { week_start: WeekStart }>('/preferences'),
    ])
      .then(([savedProfile, preferences]) => {
        if (savedProfile) profile = savedProfile;
        weekStart = preferences.week_start;
        showAllHours = preferences.diary_show_all_hours;
        mobileHours = preferences.diary_show_all_hours_mobile ?? showAllHours;
        startHour = preferences.diary_start_hour;
        endHour = preferences.diary_end_hour;
        loaded = true;
      })
      .catch(
        () => (error = 'Could not load user settings. Reload before saving.'),
      )
      .finally(() => (loading = false));
  });
  async function saveProfile(event: SubmitEvent) {
    event.preventDefault();
    if (!loaded || busy) return;
    busy = true;
    error = '';
    message = '';
    try {
      await api('/profile', {
        method: 'PUT',
        ...json(profile),
      });
      message = 'Profile saved. Existing program priors are unchanged.';
    } catch {
      error = 'Could not save profile';
    } finally {
      busy = false;
    }
  }
  async function saveDiaryHours() {
    if (!loaded || busy) return;
    busy = true;
    error = '';
    message = '';
    try {
      const preferences = await api<{ weight_unit: string }>('/preferences');
      await api('/preferences', {
        method: 'PUT',
        ...json({
          weight_unit: preferences.weight_unit,
          diary_show_all_hours: showAllHours,
          diary_show_all_hours_mobile: mobileHours,
          diary_start_hour: startHour,
          diary_end_hour: endHour,
        }),
      });
      message = 'Diary display preference saved.';
    } catch {
      error = 'Could not save diary display preference';
    } finally {
      busy = false;
    }
  }
  async function saveWeekStart() {
    if (!loaded || busy) return;
    busy = true;
    error = '';
    message = '';
    try {
      const preferences = await api<{ weight_unit: string }>('/preferences');
      await api('/preferences', {
        method: 'PUT',
        ...json({
          weight_unit: preferences.weight_unit,
          week_start: weekStart,
        }),
      });
      message = 'Week preference saved.';
    } catch {
      error = 'Could not save week preference';
    } finally {
      busy = false;
    }
  }
</script>

<ThemeSettings />
<AccountSettings />
{#if error}<p role="alert" class="error">{error}</p>{/if}
{#if message}<p role="status">{message}</p>{/if}
{#if loading}<p>Loading user settings…</p>{:else}
  <form class="card" onsubmit={saveProfile}>
    <h2>User profile</h2>
    <p>
      These fields seed expenditure estimates and suggestions for new programs.
      Existing frozen program priors do not change when you edit your profile.
    </p>
    <label
      >Formula sex <select bind:value={profile.formula_sex}>
        <option value="female">Female coefficient</option><option value="male"
          >Male coefficient</option
        >
      </select></label
    >
    <label
      >Birth date <input
        type="date"
        required
        bind:value={profile.birth_date}
      /></label
    >
    <label
      >Height (cm) <input
        type="number"
        min="50"
        max="250"
        step="0.1"
        required
        bind:value={profile.height_cm}
      /></label
    >
    <label
      >Activity factor <input
        type="number"
        min="1"
        max="3"
        step="0.05"
        required
        bind:value={profile.activity_factor}
      /></label
    >
    <button class="action" type="submit" disabled={busy || !loaded}
      >Save profile</button
    >
  </form>
  <section class="card" aria-label="Diary display preferences">
    <h2>Diary display</h2>
    <label
      ><input type="checkbox" bind:checked={showAllHours} /> Show empty hours on desktop</label
    >
    <label><input type="checkbox" bind:checked={mobileHours} /> Show empty hours on mobile</label>
    <label
      >First hour <select
        bind:value={startHour}
        disabled={(!showAllHours && !mobileHours) || busy}
      >
        {#each hours as hour}<option value={hour}>{diaryHourLabel(hour)}</option
          >{/each}
      </select></label
    >
    <label
      >Last hour (inclusive) <select
        bind:value={endHour}
        disabled={(!showAllHours && !mobileHours) || busy}
      >
        {#each hours as hour}<option value={hour}>{diaryHourLabel(hour)}</option
          >{/each}
      </select></label
    >
    <p>
      Both endpoints are included. Choose 7 AM to Midnight to show those hours,
      or Midnight to 11 PM for all 24. Ranges can cross midnight; headers stay
      in date order, with midnight at the start of the selected day. Hours with
      logged foods always remain visible.
    </p>
    <p>
      Each hour’s plus menu offers food search, barcode scan and Describe food,
      defaulting to that date and hour.
    </p>
    <button disabled={busy || !loaded} onclick={saveDiaryHours}
      >Save diary display preference</button
    >
  </section>
  <section class="card" aria-label="Week preferences">
    <h2>Diary & program week</h2>
    <label
      >First day of week <select bind:value={weekStart}>
        <option value="monday">Monday</option><option value="sunday"
          >Sunday</option
        >
      </select></label
    >
    <p>
      Also sets the program check-in day. Existing check-ins remain in history.
    </p>
    <button disabled={busy || !loaded} onclick={saveWeekStart}
      >Save week preference</button
    >
  </section>
{/if}
