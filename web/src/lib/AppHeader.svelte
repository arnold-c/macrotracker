<script lang="ts">
  import { page } from '$app/state';

  let { title, date }: { title: string; date?: string } = $props();
  let selectedDate = $derived(date || page.url.searchParams.get('date') || '');
  const dated = (path: string) => selectedDate ? `${path}?date=${encodeURIComponent(selectedDate)}` : path;
</script>

<header class="app-header">
  <a class="icon-link" href="/settings" aria-label="Settings" title="Settings">
    <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06-2.87 2.87-.06-.06A1.7 1.7 0 0 0 15 19.4a1.7 1.7 0 0 0-1.2 1.6v.1h-4v-.1A1.7 1.7 0 0 0 8.6 19.4a1.7 1.7 0 0 0-1.87.34l-.06.06-2.87-2.87.06-.06A1.7 1.7 0 0 0 4.2 15a1.7 1.7 0 0 0-1.6-1.2h-.1v-4h.1A1.7 1.7 0 0 0 4.2 8.6a1.7 1.7 0 0 0-.34-1.87L3.8 6.67 6.67 3.8l.06.06A1.7 1.7 0 0 0 8.6 4.2 1.7 1.7 0 0 0 9.8 2.6v-.1h4v.1A1.7 1.7 0 0 0 15 4.2a1.7 1.7 0 0 0 1.87-.34l.06-.06 2.87 2.87-.06.06A1.7 1.7 0 0 0 19.4 8.6a1.7 1.7 0 0 0 1.6 1.2h.1v4H21a1.7 1.7 0 0 0-1.6 1.2Z" />
    </svg>
  </a>
  <h1>{title}</h1>
  <nav class="main-nav" aria-label="Main navigation">
    <a href={dated('/diary')} aria-current={page.url.pathname === '/diary' ? 'page' : undefined}>Diary</a>
    <a href="/" aria-current={page.url.pathname === '/' || page.url.pathname.startsWith('/progress') || ['/weight', '/expenditure', '/balance'].includes(page.url.pathname) ? 'page' : undefined}>Progress</a>
    <a href="/goals" aria-current={page.url.pathname === '/goals' || page.url.pathname.startsWith('/programs') ? 'page' : undefined}>Goals & Programs</a>
    <a href="/library" aria-current={page.url.pathname.startsWith('/library') ? 'page' : undefined}>Library</a>
  </nav>
  <details class="add-menu">
    <summary class="action" aria-label="Add items" title="Add items">+</summary>
    <div class="add-options">
      <a href={dated('/foods')}>Add food to diary</a>
      <a href="/weight/new">Add weigh-in</a>
      <a href={dated('/scan')}>Scan barcode</a>
      <a href={dated('/describe')}>Describe food</a>
      <a href={dated('/custom-food')}>Create custom food</a>
      <a href="/recipe">Create recipe</a>
    </div>
  </details>
</header>
