<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { BookOpen, ChartLine, Target, Library, Plus, Settings, Utensils, Scale,
    ScanBarcode, Sparkles, PackagePlus, ChefHat, ChevronLeft, ChevronRight,
    ChevronUp, ChevronDown } from '@lucide/svelte';
  import { activeSection } from './navigation';
  import { api, apiOptional, localDay } from './api';
  import { checkInDue, type CheckInTarget } from './weekly-check-in';
  import type { WeekStart } from './diary-calendar';

  let weeklyReminder = $state(false);
  import { needsWeighIn } from './weigh-in-reminder';

  let missingWeighIn = $state(false);

  const storageKey = 'nav-hidden';
  let { date }: { date?: string } = $props();
  let hidden = $state(false);
  let selectedDate = $derived(date || page.url.searchParams.get('date') || '');
  let section = $derived(activeSection(page.url.pathname));
  const dated = (path: string) => selectedDate ? `${path}?date=${encodeURIComponent(selectedDate)}` : path;

  onMount(() => {
    try { hidden = localStorage.getItem(storageKey) === '1'; } catch { /* storage unavailable */ }
    let active = true;
    async function refreshReminder() {
      try {
        const measurements = await api<{ local_date: string }[]>('/weigh-ins');
        if (active) missingWeighIn = needsWeighIn(measurements);
        const today = localDay(new Date());
        const [preferences, target, goal] = await Promise.all([
          api<{ week_start: WeekStart }>('/preferences'),
          apiOptional<CheckInTarget>(`/targets/${today}`),
          apiOptional<unknown>('/goal')
        ]);
        if (active) weeklyReminder = goal !== null && checkInDue(today, preferences.week_start, target);
      } catch { if (active) missingWeighIn = false; /* Unknown is not missing. */ }
    }
    void refreshReminder();
    const interval = window.setInterval(refreshReminder, 60_000);
    window.addEventListener('focus', refreshReminder);
    return () => {
      active = false;
      window.clearInterval(interval);
      window.removeEventListener('focus', refreshReminder);
    };
  });
  $effect(() => {
    if (hidden) document.documentElement.dataset.nav = 'hidden';
    else delete document.documentElement.dataset.nav;
  });
  function toggle() {
    hidden = !hidden;
    try { localStorage.setItem(storageKey, hidden ? '1' : '0'); } catch { /* ignore */ }
  }
</script>

<nav class="main-nav" id="main-nav" aria-label="Main navigation" inert={hidden}>
  <a class="icon-action" href="/settings" aria-label="Settings" title="Settings"
    aria-current={page.url.pathname.startsWith('/settings') ? 'page' : undefined}>
    <Settings size={22} strokeWidth={1.5} aria-hidden="true" />
    <span class="icon-label" data-label="Settings">Settings</span>
  </a>
  <a class="icon-action" href={dated('/diary')} aria-current={section === 'diary' ? 'page' : undefined}>
    <BookOpen size={22} strokeWidth={1.5} aria-hidden="true" />
    <span class="icon-label" data-label="Diary">Diary</span>
  </a>
  <a class="icon-action" href="/" aria-current={section === 'progress' ? 'page' : undefined}>
    <ChartLine size={22} strokeWidth={1.5} aria-hidden="true" />
    <span class="icon-label" data-label="Progress">Progress</span>
  </a>
  <div class="goals-with-reminder">
    {#if weeklyReminder}
      <a class="weekly-reminder" href="/check-in" aria-label="Weekly goal check-in due" title="Review this week's goals">!</a>
    {/if}
  <a class="icon-action" href="/goals" aria-current={section === 'goals' ? 'page' : undefined}>
    <Target size={22} strokeWidth={1.5} aria-hidden="true" />
    <span class="icon-label" data-label="Goals">Goals &amp; Programs</span>
  </a>
  </div>
  <a class="icon-action" href="/library" aria-current={section === 'library' ? 'page' : undefined}>
    <Library size={22} strokeWidth={1.5} aria-hidden="true" />
    <span class="icon-label" data-label="Library">Library</span>
  </a>
  <a class="icon-action" href="/tutorials" aria-current={page.url.pathname.startsWith('/tutorials') ? 'page' : undefined}>
    <BookOpen size={22} strokeWidth={1.5} aria-hidden="true" />
    <span class="icon-label" data-label="Help">Tutorials</span>
  </a>
  <span class="nav-spacer"></span>
  <div class="add-with-reminder">
    {#if missingWeighIn}
      <a class="weigh-in-reminder" href="/weight/new" aria-label="No weigh-in today. Add a weigh-in" title="No weigh-in today — add a weigh-in">!</a>
    {/if}
  <details class="add-menu">
    <summary class="icon-action" aria-label="Add items" title="Add items">
      <Plus size={22} strokeWidth={1.5} aria-hidden="true" />
      <span class="icon-label" data-label="Add">Add</span>
    </summary>
    <div class="add-options">
      <a href={dated('/foods')}><Utensils size={18} strokeWidth={1.5} aria-hidden="true" />Add food to diary</a>
      <a href="/weight/new"><Scale size={18} strokeWidth={1.5} aria-hidden="true" />Add weigh-in</a>
      <a href={dated('/scan')}><ScanBarcode size={18} strokeWidth={1.5} aria-hidden="true" />Scan barcode</a>
      <a href={dated('/describe')}><Sparkles size={18} strokeWidth={1.5} aria-hidden="true" />Describe food</a>
      <a href={dated('/custom-food')}><PackagePlus size={18} strokeWidth={1.5} aria-hidden="true" />Create custom food</a>
      <a href="/recipe"><ChefHat size={18} strokeWidth={1.5} aria-hidden="true" />Create recipe</a>
    </div>
  </details>
  </div>
</nav>
<button class="nav-toggle" type="button" onclick={toggle} aria-controls="main-nav"
  aria-expanded={!hidden} aria-label={hidden ? 'Show menu' : 'Hide menu'}
  title={hidden ? 'Show menu' : 'Hide menu'}>
  <span class="vertical when-shown"><ChevronDown size={16} aria-hidden="true" /></span>
  <span class="vertical when-hidden"><ChevronUp size={16} aria-hidden="true" /></span>
  <span class="horizontal when-shown"><ChevronLeft size={16} aria-hidden="true" /></span>
  <span class="horizontal when-hidden"><ChevronRight size={16} aria-hidden="true" /></span>
</button>

<style>
  .add-with-reminder, .goals-with-reminder { position: relative; }
  .weekly-reminder { background: #2463a2; }
  .weigh-in-reminder { background: #234b3b; }
  .weigh-in-reminder, .weekly-reminder {
    position: absolute;
    top: -0.65rem;
    right: 0;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 1.25rem;
    height: 1.25rem;
    border-radius: 50%;
    color: white;
    font-weight: 700;
    font-size: 0.9rem;
    text-decoration: none;
  }
</style>
