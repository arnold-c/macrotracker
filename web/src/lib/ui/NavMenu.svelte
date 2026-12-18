<script lang="ts">
  import { reportQuery } from '$lib/api';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import {
    BookOpen,
    NotebookPen,
    ChartLine,
    Target,
    Library,
    Settings,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    CircleQuestionMark,
  } from '@lucide/svelte';
  import AddMenu from './AddMenu.svelte';
  import { shortcutHelp } from './shortcut-help';
  import { activeSection, needsWeighIn } from './navigation';
  import { api, apiOptional, localDay } from '../api';
  import { checkInDue, type CheckInTarget } from '../progress/weekly-check-in';
  import type { WeekStart } from '../diary/diary-calendar';
  import type { WeighIn } from '../progress/weigh-ins';

  const showShortcuts = shortcutHelp();
  let weeklyReminder = $state(false);

  let missingWeighIn = $state(false);

  const storageKey = 'nav-hidden';
  let { date }: { date?: string } = $props();
  let hidden = $state(false);
  let selectedDate = $derived(date || page.url.searchParams.get('date') || '');
  let section = $derived(activeSection(page.url.pathname));
  const dated = (path: string) =>
    selectedDate ? `${path}?date=${encodeURIComponent(selectedDate)}` : path;

  onMount(() => {
    try {
      hidden = localStorage.getItem(storageKey) === '1';
    } catch {
      /* storage unavailable */
    }
    let active = true;
    async function refreshReminder() {
      try {
        const measurements = await api<WeighIn[]>('/weigh-ins');
        if (active) missingWeighIn = needsWeighIn(measurements);
        const today = localDay(new Date());
        const [preferences, target, goal] = await Promise.all([
          api<{ week_start: WeekStart }>('/preferences'),
          apiOptional<CheckInTarget>(
            `/targets/${today}${reportQuery({}, today)}`,
          ),
          apiOptional<unknown>('/goal'),
        ]);
        if (active)
          weeklyReminder =
            goal !== null && checkInDue(today, preferences.week_start, target);
      } catch {
        if (active) missingWeighIn = false; /* Unknown is not missing. */
      }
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
    try {
      localStorage.setItem(storageKey, hidden ? '1' : '0');
    } catch {
      /* ignore */
    }
  }
</script>

<nav class="main-nav" id="main-nav" aria-label="Main navigation" inert={hidden}>
  <!-- On phones the brand dissolves (display: contents) and Settings joins the bar. -->
  <div class="nav-brand">
    <span class="brand-mark" aria-hidden="true"></span>
    <span class="brand-name">Macro Tracker</span>
    <a
      class="icon-action nav-settings"
      href="/settings"
      aria-label="Settings"
      title="Settings"
      aria-current={page.url.pathname.startsWith('/settings')
        ? 'page'
        : undefined}
    >
      <Settings size={20} strokeWidth={1.75} aria-hidden="true" />
      <span class="icon-label" data-label="Settings">Settings</span>
    </a>
  </div>
  <!-- First on desktop; the phone bar centres it with CSS order. -->
  <div class="add-with-reminder">
    {#if missingWeighIn}
      <a
        class="weigh-in-reminder"
        href="/weight/new"
        aria-label="No weigh-in today. Add a weigh-in"
        title="No weigh-in today — add a weigh-in">!</a
      >
    {/if}
    <AddMenu date={selectedDate} />
  </div>
  <a
    class="icon-action nav-primary"
    href={dated('/diary')}
    aria-current={section === 'diary' ? 'page' : undefined}
  >
    <NotebookPen size={20} strokeWidth={1.75} aria-hidden="true" />
    <span class="icon-label" data-label="Diary">Diary</span>
  </a>
  <a
    class="icon-action nav-primary"
    href="/progress"
    aria-current={section === 'progress' ? 'page' : undefined}
  >
    <ChartLine size={20} strokeWidth={1.75} aria-hidden="true" />
    <span class="icon-label" data-label="Progress">Progress</span>
  </a>
  <div class="goals-with-reminder nav-primary">
    {#if weeklyReminder}
      <a
        class="weekly-reminder"
        href="/check-in"
        aria-label="Weekly goal check-in due"
        title="Review this week's goals">!</a
      >
    {/if}
    <a
      class="icon-action"
      href="/goals"
      aria-current={section === 'goals' ? 'page' : undefined}
    >
      <Target size={20} strokeWidth={1.75} aria-hidden="true" />
      <span class="icon-label" data-label="Goals"
        >Goals<span class="label-extra"> &amp; Programs</span></span
      >
    </a>
  </div>
  <a
    class="icon-action"
    href="/library"
    aria-current={section === 'library' ? 'page' : undefined}
  >
    <Library size={20} strokeWidth={1.75} aria-hidden="true" />
    <span class="icon-label" data-label="Library">Library</span>
  </a>
  <a
    class="icon-action"
    href="/tutorials"
    aria-current={page.url.pathname.startsWith('/tutorials')
      ? 'page'
      : undefined}
  >
    <BookOpen size={20} strokeWidth={1.75} aria-hidden="true" />
    <span class="icon-label" data-label="Help">Tutorials</span>
  </a>
  <button
    type="button"
    class="icon-action shortcuts-help"
    onclick={showShortcuts}
    aria-label="Keyboard shortcuts"
    aria-keyshortcuts="?"
    title="Keyboard shortcuts (?)"
  >
    <CircleQuestionMark size={20} strokeWidth={1.75} aria-hidden="true" />
    <span class="icon-label" data-label="Shortcuts">Shortcuts</span>
  </button>
</nav>
<button
  class="nav-toggle"
  type="button"
  onclick={toggle}
  aria-controls="main-nav"
  aria-expanded={!hidden}
  aria-label={hidden ? 'Show menu' : 'Hide menu'}
  title={hidden ? 'Show menu' : 'Hide menu'}
>
  <span class="vertical when-shown"
    ><ChevronDown size={16} aria-hidden="true" /></span
  >
  <span class="vertical when-hidden"
    ><ChevronUp size={16} aria-hidden="true" /></span
  >
  <span class="horizontal when-shown"
    ><ChevronLeft size={16} aria-hidden="true" /></span
  >
  <span class="horizontal when-hidden"
    ><ChevronRight size={16} aria-hidden="true" /></span
  >
</button>

<style>
  /* Keyboard help is for desktop; the phone bar keeps its seven slots. */
  .shortcuts-help {
    display: none;
  }
  @media (min-width: 900px) {
    .shortcuts-help {
      display: inline-flex;
    }
  }
  .goals-with-reminder {
    position: relative;
  }
  /* Phones anchor the Add menu to the whole bar so it can open centred. */
  .add-with-reminder {
    position: static;
  }
  @media (min-width: 900px) {
    .add-with-reminder {
      position: relative;
    }
  }
  .weekly-reminder {
    background: var(--info);
  }
  .weigh-in-reminder {
    background: var(--accent);
  }
  .weigh-in-reminder,
  .weekly-reminder {
    position: absolute;
    top: 0.1rem;
    right: 0.35rem;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 1.2rem;
    height: 1.2rem;
    border-radius: 50%;
    box-shadow: 0 0 0 2px var(--surface);
    color: var(--on-accent);
    font-weight: 700;
    font-size: 0.75rem;
    text-decoration: none;
  }
  /* Mobile: the Add button is centred in the bar, so is its badge. */
  @media (max-width: 899.98px) {
    .weigh-in-reminder {
      top: -1rem;
      left: calc(50% + 0.75rem);
      right: auto;
    }
  }
  @media (min-width: 900px) {
    .weekly-reminder {
      top: 50%;
      right: 0.6rem;
      transform: translateY(-50%);
    }
    .weigh-in-reminder {
      top: 0.1rem;
      right: -0.4rem;
    }
  }
</style>
