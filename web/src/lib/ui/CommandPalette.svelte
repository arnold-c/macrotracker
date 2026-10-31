<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { localDay } from '$lib/api';
  import { ignoresShortcuts, matchShortcut } from './shortcuts';
  let dialog: HTMLDialogElement;
  let query = $state('');
  let actions = $state<{ label: string; run: () => void }[]>([]);
  const panes = [
    ['Diary', '/diary'], ['Goals & Programs', '/goals'], ['Progress', '/progress'],
    ['Weight', '/weight'], ['Expenditure', '/expenditure'], ['Calorie balance', '/balance'],
    ['Macros', '/macros'], ['Library / food search', '/foods'], ['Weekly check-in', '/check-in'],
    ['Settings / profile', '/settings'], ['Import', '/import'], ['Library', '/library'], ['Tutorials', '/tutorials'],
    ['Add weigh-in', '/weight/new'], ['Describe food', '/describe'], ['Scan barcode', '/scan'],
    ['Create custom food', '/custom-food'], ['Create recipe', '/recipe'], ['Create program', '/programs/new'],
  ];
  function close() { dialog.close(); }
  function open() {
    query = '';
    actions = [
      ...panes.map(([label, href]) => ({ label, run: () => { close(); void goto(href); } })),
      ...Array.from(document.querySelectorAll<HTMLElement>('main button, main a, main summary'))
        .filter((node) => node.getClientRects().length && !node.matches(':disabled'))
        .map((node) => ({ label: node.getAttribute('aria-label') || node.textContent?.trim() || '', run: () => { close(); node.click(); } }))
        .filter((action) => action.label),
    ];
    dialog.showModal();
  }
  const filtered = $derived(actions.filter((action) => action.label.toLowerCase().includes(query.toLowerCase())));
  function keydown(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k' && !event.isComposing) {
      event.preventDefault();
      if (dialog.open) close(); else open();
      return;
    }
    if (event.metaKey || event.ctrlKey || ignoresShortcuts(event) || document.querySelector('dialog[open], [role="dialog"]')) return;
    const pressed = [...pending, event.key];
    clearPending();
    const match = matchShortcut(pressed, page.url.pathname, page.url.searchParams.get('date') || localDay(new Date()));
    if (!match) return;
    event.preventDefault();
    if (match === 'pending') {
      pending = pressed;
      pendingTimer = setTimeout(clearPending, sequenceTimeoutMs);
    } else void goto(match.href);
  }
  // Keys pressed so far in a sequence such as G then D.
  const sequenceTimeoutMs = 1500;
  let pending: string[] = [];
  let pendingTimer: ReturnType<typeof setTimeout> | undefined;
  function clearPending() {
    clearTimeout(pendingTimer);
    pending = [];
  }
</script>

<!-- Capture first so a completed or pending sequence (e.g. G then T) is not
     also handled by page-level shortcuts such as the charts' T and 1–7. -->
<svelte:window onkeydowncapture={keydown} />
<dialog bind:this={dialog} aria-label="Command palette">
  <form onsubmit={(event) => { event.preventDefault(); filtered[0]?.run(); }}>
    <label>Find a page or action<input type="search" bind:value={query} /></label>
    <button type="button" onclick={close}>Close</button>
  </form>
  <ul>{#each filtered as action}<li><button onclick={action.run}>{action.label}</button></li>{/each}</ul>
  {#if !filtered.length}<p>No matching commands.</p>{/if}
</dialog>

<style>
  dialog { width: min(36rem, 90vw); max-height: 80vh; border: 1px solid var(--line); border-radius: 1rem; background: var(--paper); color: var(--ink); }
  dialog::backdrop { background: #0008; }
  ul { list-style: none; padding: 0; }
  li button { width: 100%; text-align: left; }
</style>
