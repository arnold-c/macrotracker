<script lang="ts">
  import { goto } from '$app/navigation';
  import { moveSelection } from './command-palette';
  import SearchInput from './SearchInput.svelte';
  let { onShowShortcuts }: { onShowShortcuts: () => void } = $props();
  let dialog: HTMLDialogElement;
  let query = $state('');
  // The highlighted command, run by Enter; the first match by default.
  let active = $state(0);
  let actions = $state<{ label: string; run: () => void }[]>([]);
  const panes = [
    ['Diary', '/diary'], ['Goals & Programs', '/goals'], ['Progress', '/progress'],
    ['Weight', '/weight'], ['Expenditure', '/expenditure'], ['Calorie balance', '/balance'],
    ['Macros', '/macros'], ['Library / food search', '/foods'], ['Weekly check-in', '/check-in'],
    ['Settings / profile', '/settings'], ['Appearance / colour schemes', '/settings/appearance'], ['App / connect a phone or Mac', '/settings/app'], ['Import', '/import'], ['Library', '/library'], ['Tutorials', '/tutorials'],
    ['Add weigh-in', '/weight/new'], ['Describe food', '/describe'], ['Scan barcode', '/scan'],
    ['Scan food label', '/custom-food?scan=label'],
    ['Create custom food', '/custom-food'], ['Create recipe', '/recipe'], ['Create program', '/programs/new'],
  ];
  function close() { dialog.close(); }
  function open() {
    query = '';
    active = 0;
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
  const optionId = (index: number) => `command-palette-option-${index}`;
  function keydown(event: KeyboardEvent) {
    const next = moveSelection(event.key, active, filtered.length);
    if (next === null) return;
    event.preventDefault();
    active = next;
    document.getElementById(optionId(next))?.scrollIntoView({ block: 'nearest' });
  }
</script>

<dialog bind:this={dialog} aria-label="Command palette">
  <form onsubmit={(event) => { event.preventDefault(); filtered[active]?.run(); }}>
    <SearchInput
      label="Find a page or action"
      role="combobox"
      aria-expanded="true"
      aria-controls="command-palette-options"
      aria-activedescendant={filtered.length ? optionId(active) : undefined}
      bind:value={query}
      oninput={() => (active = 0)}
      onkeydown={keydown}
      onClear={() => (active = 0)}
    />
  </form>
  <ul id="command-palette-options" role="listbox" aria-label="Commands">
    {#each filtered as action, index}
      <!-- Focus stays in the combobox input, which handles arrow keys and
           Enter for the active option (aria-activedescendant pattern). -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li
        id={optionId(index)}
        role="option"
        aria-selected={index === active}
        onclick={action.run}
        onpointermove={() => (active = index)}
      >{action.label}</li>
    {/each}
  </ul>
  {#if !filtered.length}<p>No matching commands.</p>{/if}
</dialog>

<style>
  dialog { width: min(36rem, 90vw); max-height: 80vh; }
  ul { list-style: none; padding: 0; }
  li { padding: 0.55rem 0.75rem; border-radius: var(--radius-sm); cursor: pointer; }
  li[aria-selected='true'] { background: var(--accent-soft); color: var(--accent-ink); font-weight: 600; }
</style>
