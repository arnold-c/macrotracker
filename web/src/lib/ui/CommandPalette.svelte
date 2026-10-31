<script lang="ts">
  import { goto } from '$app/navigation';
  let { onShowShortcuts }: { onShowShortcuts: () => void } = $props();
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
      { label: 'Keyboard shortcuts', run: () => { close(); onShowShortcuts(); } },
      ...Array.from(document.querySelectorAll<HTMLElement>('main button, main a, main summary'))
        .filter((node) => node.getClientRects().length && !node.matches(':disabled'))
        .map((node) => ({ label: node.getAttribute('aria-label') || node.textContent?.trim() || '', run: () => { close(); node.click(); } }))
        .filter((action) => action.label),
    ];
    dialog.showModal();
  }
  export function toggle() {
    if (dialog.open) close(); else open();
  }
  const filtered = $derived(actions.filter((action) => action.label.toLowerCase().includes(query.toLowerCase())));
</script>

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
