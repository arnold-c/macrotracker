<script lang="ts">
  import { Copy, Redo2, Trash2, Undo2 } from '@lucide/svelte';
  import {
    allSchemes,
    colourGroups,
    deleteScheme,
    duplicateScheme,
    isCustom,
    normaliseHex,
    schemeById,
    selectScheme,
    updateScheme,
    type ColourToken,
    type SchemeBase,
    type SchemeState,
  } from './colour-schemes';
  import {
    emptyHistory,
    historyKey,
    record,
    redo,
    undo,
    type EditHistory,
  } from './edit-history';
  import {
    activeTheme,
    colourSchemes,
    schemeSync,
    setColourSchemes,
    setThemePreference,
  } from './theme';

  const modes: { base: SchemeBase; label: string }[] = [
    { base: 'light', label: 'Light mode uses' },
    { base: 'dark', label: 'Dark mode uses' },
  ];
  const uid = $props.id();
  const newId = () =>
    globalThis.crypto?.randomUUID?.() ??
    `scheme-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;

  // Start on the scheme currently on screen.
  let editingId = $state($colourSchemes.selected[$activeTheme]);
  let editing = $derived(
    schemeById($colourSchemes, editingId) ??
      schemeById($colourSchemes, $colourSchemes.selected[$activeTheme])!,
  );
  let editable = $derived(isCustom(editing));

  // Every change to schemes can be undone for as long as this page is open.
  let history = $state.raw<EditHistory<SchemeState>>(emptyHistory());
  // Changes in one session (a picker drag or typing a hex code) share a step.
  let session = '';
  function commit(next: SchemeState, group = '') {
    if (!group || group !== session) history = record(history, $colourSchemes);
    session = group;
    setColourSchemes(next);
  }
  const endSession = () => (session = '');
  function step(direction: 'undo' | 'redo') {
    const result = (direction === 'undo' ? undo : redo)(
      history,
      $colourSchemes,
    );
    if (!result) return;
    history = result.history;
    session = '';
    setColourSchemes(result.value);
  }
  function historyShortcut(event: KeyboardEvent) {
    const action = historyKey(event);
    if (!action) return;
    // Other text fields (e.g. the scheme name) keep the browser's own undo.
    const target = event.target as Element | null;
    if (
      target?.matches(
        'input:not([type="color"]):not([data-colour-history]), textarea, select, [contenteditable]',
      )
    )
      return;
    event.preventDefault();
    step(action);
  }

  function duplicate() {
    const id = newId();
    commit(duplicateScheme($colourSchemes, editing, id));
    editingId = id;
  }
  function remove() {
    if (!confirm(`Delete the colour scheme “${editing.name}”?`)) return;
    const base = editing.base;
    commit(deleteScheme($colourSchemes, editing.id));
    editingId = $colourSchemes.selected[base];
  }
  function recolour(token: ColourToken, value: string, group: string) {
    if (editing.colours[token] === value) return;
    commit(
      updateScheme($colourSchemes, editing.id, { colour: [token, value] }),
      group,
    );
  }
  const rename = (name: string) =>
    commit(updateScheme($colourSchemes, editing.id, { name }));
  /** Apply a typed code once it is a whole `#rrggbb`; shorter forms such
   * as `#f80` wait for the field to be committed. */
  function typeHex(token: ColourToken, text: string) {
    if (/^#?[0-9a-f]{6}$/i.test(text.trim()))
      recolour(token, normaliseHex(text)!, `hex:${token}`);
  }
  function commitHex(token: ColourToken, input: HTMLInputElement) {
    const value = normaliseHex(input.value);
    if (value) recolour(token, value, `hex:${token}`);
    input.value = value ?? editing.colours[token];
    endSession();
  }
  let onScreen = $derived(
    $activeTheme === editing.base &&
      $colourSchemes.selected[editing.base] === editing.id,
  );
  function show() {
    commit(selectScheme($colourSchemes, editing.base, editing.id));
    setThemePreference(editing.base);
  }
</script>

<svelte:window onkeydown={historyShortcut} />

<section class="card" aria-label="Colour schemes">
  <h2>Colour schemes</h2>
  <div class="scheme-modes">
    {#each modes as mode (mode.base)}
      <label
        >{mode.label}
        <select
          value={$colourSchemes.selected[mode.base]}
          onchange={(event) =>
            commit(
              selectScheme(
                $colourSchemes,
                mode.base,
                event.currentTarget.value,
              ),
            )}
        >
          {#each allSchemes($colourSchemes).filter((scheme) => scheme.base === mode.base) as scheme (scheme.id)}
            <option value={scheme.id}>{scheme.name}</option>
          {/each}
        </select></label
      >
    {/each}
  </div>

  <div class="edit-heading">
    <h3>Edit a scheme</h3>
    <div class="history-actions">
      <button
        type="button"
        class="icon-button"
        aria-label="Undo colour change"
        title="Undo (⌘Z / Ctrl+Z)"
        aria-keyshortcuts="Meta+Z Control+Z"
        disabled={!history.past.length}
        onclick={() => step('undo')}
        ><Undo2 size={18} strokeWidth={1.75} aria-hidden="true" /></button
      >
      <button
        type="button"
        class="icon-button"
        aria-label="Redo colour change"
        title="Redo (⇧⌘Z / Ctrl+Shift+Z)"
        aria-keyshortcuts="Meta+Shift+Z Control+Shift+Z"
        disabled={!history.future.length}
        onclick={() => step('redo')}
        ><Redo2 size={18} strokeWidth={1.75} aria-hidden="true" /></button
      >
    </div>
  </div>
  <div class="scheme-picker">
    <label
      >Scheme
      <select bind:value={editingId}>
        {#each allSchemes($colourSchemes) as scheme (scheme.id)}
          <option value={scheme.id}
            >{scheme.name} ({scheme.base === 'light'
              ? 'light'
              : 'dark'})</option
          >
        {/each}
      </select></label
    >
    <button type="button" onclick={duplicate}
      ><Copy size={16} strokeWidth={1.75} aria-hidden="true" />Duplicate</button
    >
    {#if editable}
      <button type="button" class="delete-scheme" onclick={remove}
        ><Trash2
          size={16}
          strokeWidth={1.75}
          aria-hidden="true"
        />Delete</button
      >
    {/if}
  </div>

  {#if editable}
    <label
      >Name <input
        type="text"
        maxlength="40"
        value={editing.name}
        onchange={(event) =>
          rename(event.currentTarget.value.trim() || editing.name)}
      /></label
    >
  {:else}
    <p>
      <small
        >Built-in schemes can’t be changed. Duplicate one to make an editable
        copy; the copy is used for {editing.base} mode straight away.</small
      >
    </p>
  {/if}

  {#if !onScreen}
    <p class="preview-note">
      <small>This scheme isn’t on screen.</small>
      <button type="button" class="quiet" onclick={show}
        >Use it in {editing.base} mode now</button
      >
    </p>
  {/if}

  {#each colourGroups as group (group.label)}
    <fieldset class="colour-group" disabled={!editable}>
      <legend>{group.label}</legend>
      <div class="colour-grid">
        {#each group.tokens as token (token.key)}
          <div class="colour-field">
            <input
              type="color"
              aria-label={`${token.label} colour`}
              value={editing.colours[token.key]}
              oninput={(event) =>
                recolour(
                  token.key,
                  event.currentTarget.value,
                  `picker:${token.key}`,
                )}
              onchange={endSession}
            />
            <span>
              <label for={`${uid}-${token.key}`}>{token.label}</label>
              <input
                id={`${uid}-${token.key}`}
                class="hex-input"
                type="text"
                data-colour-history
                maxlength="7"
                spellcheck="false"
                autocomplete="off"
                autocapitalize="none"
                placeholder="#rrggbb"
                title="Hex code, e.g. #c2410c or #f80"
                value={editing.colours[token.key]}
                oninput={(event) =>
                  typeHex(token.key, event.currentTarget.value)}
                onchange={(event) => commitHex(token.key, event.currentTarget)}
              />
            </span>
          </div>
        {/each}
      </div>
    </fieldset>
  {/each}
  <p class="sync-status" role="status">
    <small class:error={$schemeSync === 'error'}
      >{$schemeSync === 'error'
        ? 'Couldn’t save to your account. Changes are kept on this device and saved with your next change.'
        : $schemeSync === 'saving'
          ? 'Saving to your account…'
          : 'Colour schemes are saved to your account and shared with your other devices.'}</small
    >
  </p>
  <p>
    <small
      >Lighter tints, focus rings and status backgrounds are worked out from
      these colours.</small
    >
  </p>
</section>

<style>
  .scheme-modes {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr));
    gap: 0 1rem;
  }
  h3 {
    margin: 0;
  }
  .edit-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    margin: 0.75rem 0 0.25rem;
  }
  .history-actions {
    display: flex;
    gap: 0.4rem;
  }
  .history-actions .icon-button {
    width: 2.25rem;
    height: 2.25rem;
  }
  .scheme-picker {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 0.5rem;
    margin-bottom: 0.5rem;
  }
  .scheme-picker label {
    flex: 1 1 14rem;
  }
  .scheme-picker select {
    margin-bottom: 0;
  }
  .scheme-picker button {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-height: 2.75rem;
  }
  .delete-scheme {
    color: var(--error);
  }
  .preview-note {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.75rem;
  }
  .colour-group {
    margin: 1rem 0 0;
    padding: 0.75rem 1rem 1rem;
  }
  .colour-group:disabled {
    opacity: 0.75;
  }
  .colour-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 12rem), 1fr));
    gap: 0.6rem 1rem;
  }
  .colour-field {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    color: var(--ink);
  }
  .colour-field span {
    display: grid;
    min-width: 0;
  }
  .colour-field label {
    color: var(--ink);
  }
  .colour-field .hex-input {
    width: 6.5rem;
    margin: 0.15rem 0 0;
    padding: 0.2rem 0.45rem;
    border-radius: 6px;
    font-family: ui-monospace, 'SF Mono', Menlo, Consolas, monospace;
    font-size: 0.8rem;
    text-transform: lowercase;
  }
  input[type='color'] {
    flex: none;
    width: 2.25rem;
    height: 2.25rem;
    padding: 0;
    border: 1px solid var(--hairline-strong);
    border-radius: 999px;
    background: none;
    cursor: pointer;
  }
  input[type='color']::-webkit-color-swatch-wrapper {
    padding: 0;
  }
  input[type='color']::-webkit-color-swatch {
    border: 0;
    border-radius: 999px;
  }
  input[type='color']::-moz-color-swatch {
    border: 0;
    border-radius: 999px;
  }
</style>
