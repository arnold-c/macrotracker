<script lang="ts">
  import { json } from '$lib/api';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import SettingsTabs from '$lib/ui/SettingsTabs.svelte';
  import AdminTabs from '$lib/accounts/AdminTabs.svelte';
  import { page as route } from '$app/state';
  import MacroFactorImport from '$lib/data-transfer/MacroFactorImport.svelte';
  import { authentication } from '$lib/accounts/auth';
  import UserSettings from '$lib/accounts/UserSettings.svelte';
  import RestoreReview from '$lib/data-transfer/RestoreReview.svelte';
  import PersonalDataImport from '$lib/data-transfer/PersonalDataImport.svelte';
  import AdminAccounts from '$lib/accounts/AdminAccounts.svelte';
  import type { Choice, RestoreReport } from '$lib/data-transfer/data-transfer';
  import AiCredentials from '$lib/ai/AiCredentials.svelte';

  let backupFile = $state<File | null>(null);
  // The parsed backup can be tens of megabytes; keep it out of deep reactivity.
  let backupData = $state.raw<unknown>(null);
  let restorePreview = $state<RestoreReport | null>(null);
  let choices = $state<Record<string, Choice>>({});
  let defaultChoice = $state<Choice | ''>('');
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  let administrative = $derived(
    route.url.pathname.startsWith('/admin') ||
      ['ai', 'accounts', 'restore'].includes(route.url.pathname.split('/')[2]),
  );
  let section = $derived(
    route.url.pathname.split('/')[2] || (administrative ? 'overview' : 'user'),
  );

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

  async function resetData() {
    if (
      prompt(
        'This permanently deletes your diary, weights, goals, custom foods and recipes. Download a backup first. Type RESET to continue:',
      ) !== 'RESET'
    )
      return;
    busy = true;
    error = '';
    message = '';
    try {
      const response = await fetch('/api/v1/data/reset', {
        method: 'POST',
        ...json({ confirmation: 'RESET' }),
      });
      if (!response.ok)
        throw new Error(
          (await response.text()) || `Reset failed (${response.status})`,
        );
      message = 'Your user data has been reset. Reference foods were kept.';
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Reset failed';
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head><title>Settings · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title={administrative ? 'Administration' : 'Settings'} />
  {#if administrative}
    <AdminTabs current={section} />
    {#if !$authentication.account?.is_admin}<p class="error" role="alert">
        Administrator access is required.
      </p>
    {:else if section === 'overview'}
      <section class="card">
        <h2>Instance administration</h2>
        <ul>
          <li>
            <a href="/admin/ai">AI credentials, routing and diagnostics</a>
          </li>
          <li><a href="/admin/accounts">User accounts and access</a></li>
          <li><a href="/admin/restore">Restore instance data</a></li>
        </ul>
      </section>
    {/if}
  {:else}<SettingsTabs current={section} />{/if}
  {#if section === 'user'}<UserSettings />{/if}
  {#if section === 'accounts' && $authentication.account?.is_admin}<AdminAccounts
    />{/if}
  {#if section === 'ai' && $authentication.account?.is_admin}
    <AiCredentials />
  {:else}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if message}<p role="status">{message}</p>{/if}
  {/if}
  {#if section === 'export'}
    <section class="card">
      <h2>Export history</h2>
      <p>
        Personal JSON can be imported selectively into another account using
        Settings → Import. Recovery JSON preserves the original owner ID. Both
        include required catalogue foods, not the entire reference catalogues.
        Credentials and sessions are excluded.
      </p>
      <a
        class="action"
        href="/api/v1/data/personal/export"
        download="fitness-tracker-personal-data.json"
        >Export personal data (JSON)</a
      >
      <a
        class="action"
        href="/api/v1/data/export"
        download="fitness-tracker-backup.json">Download JSON recovery backup</a
      >
      <a
        class="action"
        href="/api/v1/data/export/csv"
        download="fitness-tracker-csv-backup.zip">Download CSV tables (ZIP)</a
      >
    </section>
  {/if}
  {#if section === 'restore' && $authentication.account?.is_admin}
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
  {/if}
  {#if section === 'import'}
    <PersonalDataImport />
    <MacroFactorImport />
  {/if}
  {#if section === 'reset'}
    <section class="card">
      <h2>Reset data</h2>
      <p>
        Reset permanently removes your user data, including imported history,
        custom foods, recipes, goals and diary. CNF, USDA and Open Food Facts
        reference foods remain.
      </p>
      <button class="quiet" disabled={busy} onclick={resetData}
        >Reset my data…</button
      >
    </section>
  {/if}
</main>

