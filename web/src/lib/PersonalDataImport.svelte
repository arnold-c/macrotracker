<script lang="ts">
  import RestoreReview from './RestoreReview.svelte';
  import { api } from './api';
  import {
    importCategories,
    type ImportCategory,
    type Choice,
    type RestoreReport,
  } from './data-transfer';
  let file = $state<File | null>(null);
  let categories = $state<ImportCategory[]>([
    'diary',
    'library',
    'weights',
    'programs',
  ]);
  let backup = $state.raw<unknown>(null);
  let report = $state<RestoreReport | null>(null);
  let choices = $state<Record<string, Choice>>({});
  let defaultChoice = $state<Choice | ''>('');
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  function invalidate() {
    report = null;
    backup = null;
    choices = {};
    defaultChoice = '';
    message = '';
  }
  async function request<T>(action: string, extra: object = {}): Promise<T> {
    return api<T>(`/data/personal/${action}`, {
      method: 'POST',
      credentials: 'same-origin',
      cache: 'no-store',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ backup, categories, ...extra }),
    });
  }
  async function inspect() {
    if (!file || !categories.length || busy) return;
    invalidate();
    busy = true;
    error = '';
    try {
      if (file.size > 512 * 1024 * 1024)
        throw new Error('File exceeds the 512 MiB import limit.');
      backup = JSON.parse(await file.text());
      report = await request<RestoreReport>('preview');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not inspect file';
    } finally {
      busy = false;
    }
  }
  async function confirmImport() {
    if (!report || busy) return;
    if (
      prompt(
        'Merge the selected personal data into your current account using the reviewed choices. Type IMPORT to confirm:',
      ) !== 'IMPORT'
    )
      return;
    busy = true;
    error = '';
    try {
      const result = await request<{ rows: number; report: RestoreReport }>(
        'import',
        {
          confirmation: 'IMPORT',
          resolutions: { default: defaultChoice || undefined, choices },
        },
      );
      invalidate();
      message = `Imported ${result.rows} records into your account; identical records were skipped. Your login and administrator permissions are unchanged.`;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Import failed';
    } finally {
      busy = false;
    }
  }
</script>

<section class="card" aria-label="Personal JSON import">
  <h2>Import personal JSON data</h2>
  <p>
    Copy selected data into the account you are signed in to, even if the export
    belongs to a different account. No passwords, sessions or administrator
    roles are imported.
  </p>
  <p>
    Required food/portion/recipe dependencies are included automatically.
    Diary-only dependencies remain hidden from Library. Goals &amp; Programs
    includes saved check-in targets; charts are recalculated from your resulting
    data. Import never clears an entire category.
  </p>
  <p>
    Overlapping program histories are rejected, not silently resegmented. Select
    Preferences if you need the original week-start setting for saved check-ins.
  </p>
  <label
    >Personal export or JSON recovery backup <input
      type="file"
      accept=".json,application/json"
      disabled={busy}
      onchange={(e) => {
        file = e.currentTarget.files?.[0] ?? null;
        invalidate();
      }}
    /></label
  >
  <fieldset disabled={busy}>
    <legend>Choose what to import</legend>
    {#each importCategories as category}
      <label
        ><input
          type="checkbox"
          value={category.id}
          bind:group={categories}
          onchange={invalidate}
        />
        {category.label}</label
      >
    {/each}
  </fieldset>
  <button
    class="action"
    disabled={busy || !file || !categories.length}
    onclick={inspect}>{busy ? 'Working…' : 'Preview personal import'}</button
  >
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
</section>
{#if report}
  <RestoreReview
    {report}
    bind:choices
    bind:defaultChoice
    {busy}
    action="Import"
    onconfirm={confirmImport}
    oncancel={invalidate}
  />
{/if}
