<script lang="ts">
  import { authentication, changePassword, passwordError } from './auth';
  let current = $state('');
  let password = $state('');
  let confirmation = $state('');
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  async function save(event: SubmitEvent) {
    event.preventDefault();
    error = passwordError(password, confirmation) || '';
    if (busy || error) return;
    busy = true;
    message = '';
    try {
      await changePassword(current, password);
      current = '';
      password = '';
      confirmation = '';
      message = 'Password changed. Other sessions have been signed out.';
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not change password.';
    } finally {
      busy = false;
    }
  }
</script>

<form class="card" onsubmit={save}>
  <h2>
    {$authentication.account?.must_change_password
      ? 'Replace your temporary password'
      : 'Change password'}
  </h2>
  {#if $authentication.account?.must_change_password}
    <p>
      Choose your own password before opening your diary. Your existing records
      are unchanged.
    </p>
  {/if}
  <input
    type="text"
    name="username"
    autocomplete="username"
    value={$authentication.account?.username || ''}
    hidden
  />
  <label
    >Current password <input
      type="password"
      autocomplete="current-password"
      required
      bind:value={current}
      disabled={busy}
    /></label
  >
  <label
    >New password <input
      type="password"
      autocomplete="new-password"
      minlength="12"
      required
      bind:value={password}
      disabled={busy}
    /></label
  >
  <label
    >Confirm new password <input
      type="password"
      autocomplete="new-password"
      minlength="12"
      required
      bind:value={confirmation}
      disabled={busy}
    /></label
  >
  <p>
    Use at least 12 characters. Changing your password signs out your other
    browser sessions.
  </p>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  <button class="action" type="submit" disabled={busy}
    >{busy ? 'Saving…' : 'Change password'}</button
  >
</form>
