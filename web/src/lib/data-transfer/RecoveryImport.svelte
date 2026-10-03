<script lang="ts">
  import { json } from '../api';
  import RestoreReview from './RestoreReview.svelte';
  import type { Choice, RestoreReport } from './data-transfer';
  let backupFile = $state<File | null>(null);
  // The parsed backup can be tens of megabytes; keep it out of deep reactivity.
  let backupData = $state.raw<unknown>(null);
  let restorePreview = $state<RestoreReport | null>(null);
  let choices = $state<Record<string, Choice>>({});
  let defaultChoice = $state<Choice | ''>('');
  let busy = $state(false);
  let error = $state('');
  let message = $state('');

  function chooseBackup(file: File | null) {
    backupFile = file;
    backupData = null;
    restorePreview = null;
    choices = {};
    defaultChoice = '';
  }

  async function checkBackup() {
    if (!backupFile) return;
    busy = true;
    error = '';
    message = '';
    restorePreview = null;
    choices = {};
    defaultChoice = '';
    try {
      backupData = JSON.parse(await backupFile.text());
      const response = await fetch('/api/v1/data/restore/preview', {
        method: 'POST',
        ...json({ backup: backupData }),
      });
      if (!response.ok)
        throw new Error(
          (await response.text()) || `Check failed (${response.status})`,
        );
      restorePreview = (await response.json()) as RestoreReport;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not read backup';
    } finally {
      busy = false;
    }
  }

  // Every conflict needs a decision: a bulk choice, or one per conflict when all are listed.
  const undecided = $derived(
    !restorePreview
      ? 0
      : defaultChoice
        ? 0
        : restorePreview.conflict_total -
          restorePreview.conflicts.filter((c) => choices[c.id]).length,
  );

  async function restoreData() {
    if (!backupData || !restorePreview || undecided > 0 || busy) return;
    if (
      prompt(
        'Restore merges the backup into your data using the decisions above. Type RESTORE to continue:',
      ) !== 'RESTORE'
    )
      return;
    busy = true;
    error = '';
    message = '';
    try {
      const response = await fetch('/api/v1/data/restore', {
        method: 'POST',
        ...json({
          backup: backupData,
          confirmation: 'RESTORE',
          resolutions: { default: defaultChoice || undefined, choices },
        }),
      });
      if (!response.ok)
        throw new Error(
          (await response.text()) || `Restore failed (${response.status})`,
        );
      const restored = (await response.json()) as {
        rows: number;
        report: RestoreReport;
      };
      message = `Restored ${restored.rows} records; skipped ${Object.values(restored.report.tables).reduce((n, t) => n + t.identical, 0)} identical rows. Reference foods were not changed.`;
      restorePreview = null;
      backupData = null;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Restore failed';
    } finally {
      busy = false;
    }
  }

</script>

{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if message}<p role="status">{message}</p>{/if}
    <section class="card">
      <h2>Restore JSON backup</h2>
      <p>
        Restore merges a backup into your existing data. Identical rows are
        skipped, new rows are added, and rows that differ are shown below so you
        can choose which version to keep before anything is written. This
        recovery operation requires the original owner ID. To copy selected
        records into a different account, use Settings → Import → Personal JSON.
        Older backups may require reference catalogues; new backups include
        referenced foods.
      </p>
      <label
        >Backup (.json) <input
          type="file"
          accept=".json,application/json"
          onchange={(e) => chooseBackup(e.currentTarget.files?.[0] ?? null)}
        /></label
      >
      <button
        class="action"
        disabled={busy || !backupFile}
        onclick={checkBackup}
        >{busy && !restorePreview ? 'Checking…' : 'Check backup'}</button
      >
    </section>
    {#if restorePreview}
      <RestoreReview
        report={restorePreview}
        bind:choices
        bind:defaultChoice
        {busy}
        onconfirm={restoreData}
        oncancel={() => {
          restorePreview = null;
          backupData = null;
        }}
      />
    {/if}
