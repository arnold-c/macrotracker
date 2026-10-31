<script lang="ts">
  import { page } from '$app/state';
  import { shortcutsFor } from './shortcuts';

  let dialog: HTMLDialogElement;
  const groups = $derived(shortcutsFor(page.url.pathname));

  export function open() {
    if (!dialog.open) dialog.showModal();
  }
</script>

<dialog bind:this={dialog} class="shortcut-help" aria-labelledby="shortcut-help-title">
  <header>
    <h2 id="shortcut-help-title">Keyboard shortcuts</h2>
    <button type="button" onclick={() => dialog.close()}>Close</button>
  </header>
  {#each groups as group (group.title)}
    <section>
      <h3>{group.title}</h3>
      <dl>
        {#each group.shortcuts as shortcut (shortcut.keys.join() + shortcut.label)}
          <dt>
            {#each shortcut.keys as key, index}{#if index}<span> then </span>{/if}<kbd
                >{key}</kbd
              >{/each}
          </dt>
          <dd>{shortcut.label}</dd>
        {/each}
      </dl>
    </section>
  {/each}
</dialog>

<style>
  dialog {
    width: min(32rem, 90vw);
    max-height: 80vh;
    border: 1px solid var(--line);
    border-radius: 1rem;
    background: var(--paper);
    color: var(--ink);
  }
  dialog::backdrop {
    background: #0008;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }
  h3 {
    margin-bottom: 0.4rem;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.4rem 1rem;
    margin: 0;
  }
  dt {
    white-space: nowrap;
  }
  dd {
    margin: 0;
  }
  dt span {
    color: var(--ink-soft);
    font-size: 0.85em;
  }
  kbd {
    display: inline-block;
    min-width: 1.6em;
    padding: 0.05rem 0.4rem;
    border: 1px solid var(--hairline-strong);
    border-bottom-width: 2px;
    border-radius: 0.3rem;
    background: var(--surface);
    font: inherit;
    font-size: 0.85em;
    text-align: center;
  }
</style>
