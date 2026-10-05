<script module lang="ts">
  import type { ManagedAccount } from './auth';

  // Presentation only: the server rechecks this under the write transaction.
  export function isLastEnabledAdministrator(
    target: ManagedAccount,
    accounts: ManagedAccount[],
  ): boolean {
    return target.is_admin && !target.disabled &&
      accounts.filter((account) => account.is_admin && !account.disabled).length === 1;
  }
  export function accountAccessBlockReason(
    target: ManagedAccount,
    accounts: ManagedAccount[],
    actorId: string | undefined,
  ): string | undefined {
    if (isLastEnabledAdministrator(target, accounts)) {
      return 'Add another enabled administrator before removing access';
    }
    if (target.user_id === actorId) {
      return 'You cannot disable or delete access to the account you are signed in to';
    }
  }
</script>

<script lang="ts">
  import { json } from '$lib/api';
  import { onMount } from 'svelte';
  import { api } from '../api';
  import { authentication, refreshSession, type ManagedAccount as Account } from './auth';
  let accounts = $state<Account[]>([]);
  let username = $state('');
  let temporaryPassword = $state('');
  let currentPassword = $state('');
  let administrator = $state(false);
  let resetTarget = $state<Account | null>(null);
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  async function load() {
    accounts = await api<Account[]>('/admin/accounts');
  }
  onMount(() => {
    void load().catch((cause) => {
      error = cause.message;
    });
  });
  async function mutate(path: string, body: object, success: string) {
    if (busy) return;
    if (!currentPassword) {
      error =
        'Enter your current administrator password to authorize this action.';
      return;
    }
    busy = true;
    error = '';
    message = '';
    try {
      await api(path, {
        method: 'POST',
        ...json({ current_password: currentPassword, ...body }),
      });
      currentPassword = '';
      temporaryPassword = '';
      resetTarget = null;
      await refreshSession();
      if ($authentication.account?.is_admin) await load();
      message = success;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Account action failed';
    } finally {
      busy = false;
    }
  }
  function create(event: SubmitEvent) {
    event.preventDefault();
    void mutate(
      '/admin/accounts',
      {
        username,
        temporary_password: temporaryPassword,
        is_admin: administrator,
      },
      'Account created. Supply the temporary password privately; it must be changed on first sign-in.',
    );
  }
  function setRole(account: Account) {
    if (
      !confirm(
        `${account.is_admin ? 'Remove administrator access from' : 'Grant administrator access to'} ${account.username}?`,
      )
    )
      return;
    void mutate(
      `/admin/accounts/${encodeURIComponent(account.user_id)}/role`,
      { is_admin: !account.is_admin },
      'Administrator role updated. Existing sessions use the new permissions on their next request.',
    );
  }
  function setStatus(account: Account) {
    if (!account.disabled && accountAccessBlockReason(account, accounts, $authentication.account?.user_id)) return;
    if (
      !confirm(
        `${account.disabled ? 'Enable' : 'Disable'} ${account.username}? Disabling revokes all sessions but preserves personal records.`,
      )
    )
      return;
    void mutate(
      `/admin/accounts/${encodeURIComponent(account.user_id)}/status`,
      { disabled: !account.disabled },
      'Account status updated; personal data was preserved.',
    );
  }
  function deleteAccess(account: Account) {
    if (accountAccessBlockReason(account, accounts, $authentication.account?.user_id)) return;
    if (
      !confirm(
        `Permanently delete sign-in access for ${account.username}? Sessions and credentials will be removed. Personal records are retained, but cannot be accessed by this account again. Export first if needed.`,
      )
    )
      return;
    void mutate(
      `/admin/accounts/${encodeURIComponent(account.user_id)}/delete-access`,
      {},
      'Sign-in access deleted; personal records were retained.',
    );
  }
  async function exportAccount(account: Account) {
    if (busy) return;
    if (!currentPassword) {
      error =
        'Enter your current administrator password to authorize this action.';
      return;
    }
    busy = true;
    error = '';
    message = '';
    try {
      const data = await api<unknown>(
        `/admin/accounts/${encodeURIComponent(account.user_id)}/export`,
        {
          method: 'POST',
          ...json({ current_password: currentPassword }),
        },
      );
      currentPassword = '';
      const url = URL.createObjectURL(
        new Blob([JSON.stringify(data)], { type: 'application/json' }),
      );
      const link = document.createElement('a');
      link.href = url;
      const timestamp = new Date().toISOString().slice(0, 19).replace('T', '_').replaceAll(':', '-');
      link.download = `${timestamp}Z_fitness-tracker-${account.user_id}.json`;
      link.click();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
      message = `Exported personal records for ${account.username}; credentials and sessions are excluded.`;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Export failed';
    } finally {
      busy = false;
    }
  }
  function reset(event: SubmitEvent) {
    event.preventDefault();
    if (
      !resetTarget ||
      !confirm(
        `Reset ${resetTarget.username}'s password and revoke all their sessions?`,
      )
    )
      return;
    void mutate(
      `/admin/accounts/${encodeURIComponent(resetTarget.user_id)}/password`,
      { temporary_password: temporaryPassword },
      'Password reset. All target sessions were revoked; the temporary password must be changed.',
    );
  }
</script>

<section class="card" aria-label="Administrator account management">
  <h2>Admin · Accounts</h2>
  <p>
    Multiple users can be administrators. Personal diaries and Library remain
    separate; administrator access does not switch you into another user's data.
    The last enabled administrator cannot be demoted, disabled or have access deleted.
    You cannot disable or delete access to the account you are signed in to,
    even when another administrator exists. Sign in as another administrator
    to remove this account’s access. The server rechecks these rules.
  </p>
  <p>
    Disabling preserves records and prevents sign-in. Delete access permanently
    removes credentials and sessions, not personal records. Export before
    deleting access if those records are needed.
  </p>
  <label
    >Your current administrator password <input
      type="password"
      autocomplete="current-password"
      bind:value={currentPassword}
      disabled={busy}
    /></label
  >
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  <div class="table-scroll">
    <table>
      <thead
        ><tr
          ><th>Username / internal ID</th><th>Role &amp; status</th><th
            >Actions</th
          ></tr
        ></thead
      >
      <tbody>
        {#each accounts as account (account.user_id)}
          <tr>
            <td
              ><strong>{account.username}</strong
              >{#if account.user_id === $authentication.account?.user_id}
                (you){/if}<br /><small>{account.user_id}</small></td
            >
            <td
              >{account.is_admin ? 'Administrator' : 'User'} · {account.disabled
                ? 'Disabled'
                : 'Enabled'}{#if account.must_change_password}<br />Password
                change required{/if}</td
            >
            <td>
              <button
                class="quiet"
                disabled={busy || isLastEnabledAdministrator(account, accounts)}
                title={isLastEnabledAdministrator(account, accounts) ? 'Add another enabled administrator before demoting this account' : undefined}
                onclick={() => setRole(account)}
                >{account.is_admin
                  ? 'Demote to user'
                  : 'Make administrator'}</button
              >
              <button
                class="quiet"
                disabled={busy || (!account.disabled && !!accountAccessBlockReason(account, accounts, $authentication.account?.user_id))}
                title={!account.disabled ? accountAccessBlockReason(account, accounts, $authentication.account?.user_id) : undefined}
                onclick={() => setStatus(account)}
                >{account.disabled
                  ? 'Enable account'
                  : 'Disable account'}</button
              >
              <button
                class="quiet"
                disabled={busy}
                onclick={() => {
                  resetTarget = account;
                  temporaryPassword = '';
                }}>Reset password</button
              >
              <button
                class="quiet"
                disabled={busy}
                onclick={() => exportAccount(account)}>Export user data</button
              >
              <button
                class="quiet"
                disabled={busy || !!accountAccessBlockReason(account, accounts, $authentication.account?.user_id)}
                title={accountAccessBlockReason(account, accounts, $authentication.account?.user_id)}
                onclick={() => deleteAccess(account)}
                >Delete access permanently</button
              >
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>
{#if resetTarget}
  <form class="card" onsubmit={reset}>
    <h2>Reset password for {resetTarget.username}</h2>
    <p>
      The account's role and enabled/disabled status will not change. Supply the
      new password privately.
    </p>
    <label
      >New temporary password <input
        type="password"
        required
        autocomplete="new-password"
        bind:value={temporaryPassword}
        disabled={busy}
      /></label
    >
    <button class="action" disabled={busy}>Reset and revoke sessions</button>
    <button
      type="button"
      class="quiet"
      disabled={busy}
      onclick={() => {
        resetTarget = null;
        temporaryPassword = '';
      }}>Cancel</button
    >
  </form>
{:else}
  <form class="card" onsubmit={create}>
    <h2>Create account</h2>
    <label
      >Username <input
        required
        type="text"
        autocomplete="off"
        autocapitalize="none"
        spellcheck="false"
        maxlength="64"
        bind:value={username}
        disabled={busy}
      /></label
    >
    <label
      >Temporary password <input
        required
        type="password"
        autocomplete="new-password"
        bind:value={temporaryPassword}
        disabled={busy}
      /></label
    >
    <p>
      At least 12 characters, at most 1024 UTF-8 bytes; not all whitespace.
      Username uniqueness is case-insensitive.
    </p>
    <label
      ><input type="checkbox" bind:checked={administrator} disabled={busy} /> Administrator</label
    >
    <button class="action" disabled={busy}>Create account</button>
  </form>
{/if}

<style>
  .table-scroll {
    overflow: auto;
    max-height: 28rem;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 0.6rem;
    text-align: left;
    vertical-align: top;
    border-bottom: 1px solid var(--hairline);
  }
  td small {
    overflow-wrap: anywhere;
  }
  td button {
    display: block;
    min-height: 2.75rem;
    text-align: left;
    white-space: nowrap;
  }
</style>
