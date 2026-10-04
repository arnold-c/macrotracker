<script lang="ts">
  import { api, json } from '../api';
  import { onMount } from 'svelte';
  import type { ManagedAccount } from '../accounts/auth';
  import RestoreReview from './RestoreReview.svelte';
  import type { Choice, RestoreReport } from './data-transfer';

  let { administrative = false }: { administrative?: boolean } = $props();
  let accounts = $state<ManagedAccount[]>([]);
  let target = $state('');
  let currentPassword = $state('');
  let reviewedTarget = $state('');
  let backupFile = $state<File | null>(null);
  // The parsed backup can be tens of megabytes; keep it out of deep reactivity.
  let backupData = $state.raw<unknown>(null);
  let restorePreview = $state<RestoreReport | null>(null);
  let choices = $state<Record<string, Choice>>({});
  let defaultChoice = $state<Choice | ''>('');
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  const targetName = $derived(
    accounts.find((account) => account.user_id === target)?.username ?? target,
  );
  onMount(() => {
    if (administrative) {
      void api<ManagedAccount[]>('/admin/accounts')
        .then((value) => { accounts = value; })
        .catch((cause) => {
          error = cause instanceof Error ? cause.message : 'Could not load accounts';
        });
    }
  });
  function recoveryRequest<T>(action: '' | '/preview', extra: object = {}) {
    const path = administrative
      ? `/admin/accounts/${encodeURIComponent(target)}/restore`
      : '/data/restore';
    return api<T>(`${path}${action}`, {
      method: 'POST',
      ...json({
        backup: backupData,
        ...(administrative ? { current_password: currentPassword } : {}),
        ...extra,
      }),
    });
  }

  function chooseBackup(file: File | null) {
    backupFile = file;
    backupData = null;
    restorePreview = null;
    choices = {};
    defaultChoice = '';
    reviewedTarget = '';
    message = '';
    error = '';
  }

  async function checkBackup() {
    if (
      !backupFile || busy ||
      (administrative && (!target || !currentPassword))
    ) return;
    busy = true;
    error = '';
    message = '';
    restorePreview = null;
    choices = {};
    defaultChoice = '';
    try {
      backupData = JSON.parse(await backupFile.text());
      restorePreview = await recoveryRequest<RestoreReport>('/preview');
      reviewedTarget = target;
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
    if (
      !backupData || !restorePreview || undecided > 0 || busy ||
      (administrative && (target !== reviewedTarget || !currentPassword))
    ) return;
    if (
      prompt(
        `Restore merges the backup into ${administrative ? `account ${targetName} (${target})` : 'your data'} using the decisions above. Type RESTORE to continue:`,
      ) !== 'RESTORE'
    )
      return;
    busy = true;
    error = '';
    message = '';
    try {
      const restored = await recoveryRequest<{ rows: number; report: RestoreReport }>('', {
        confirmation: 'RESTORE',
        resolutions: { default: defaultChoice || undefined, choices },
      });
      message = `Restored ${restored.rows} records${administrative ? ` into ${targetName} (${target})` : ''}; skipped ${Object.values(restored.report.tables).reduce((n, t) => n + t.identical, 0)} identical rows. Reference foods were not changed.`;
      restorePreview = null;
      backupData = null;
      currentPassword = '';
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Restore failed';
    } finally {
      busy = false;
    }
  }

</script>

{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if message}<p role="status">{message}</p>{/if}
    <section class="card" aria-label="JSON backup recovery">
      <h2>Restore JSON backup</h2>
      <p>
        Restore merges a backup into {administrative ? "the selected account’s" : "your"} existing data. Identical rows are
        skipped, new rows are added, and rows that differ are shown below so you
        can choose which version to keep before anything is written. This
        recovery operation requires the original owner ID to match
        {administrative ? "the selected account" : "the account you are signed in to"}. To copy selected
        records into a different account, use Settings → Import → Personal JSON.
        Older backups may require reference catalogues; new backups include
        referenced foods.
      </p>
      {#if administrative}
        <label>Account to restore
          <select bind:value={target} disabled={busy} onchange={() => chooseBackup(backupFile)}>
            <option value="">Choose an account…</option>
            {#each accounts as account (account.user_id)}
              <option value={account.user_id}>{account.username} — {account.user_id}{account.disabled ? ' (disabled)' : ''}</option>
            {/each}
          </select>
        </label>
        <label>Your current administrator password
          <input type="password" autocomplete="current-password" bind:value={currentPassword} disabled={busy} />
        </label>
        <p>Preview and restore both reauthenticate the administrator. Credentials,
          sessions and account permissions are never restored from this backup.</p>
      {/if}
      <label
        >Backup (.json) <input
          type="file"
          accept=".json,application/json"
          disabled={busy}
          onchange={(e) => chooseBackup(e.currentTarget.files?.[0] ?? null)}
        /></label
      >
      <button
        class="action"
        disabled={busy || !backupFile || (administrative && (!target || !currentPassword))}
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
