<script lang="ts">
  import { authentication, changeUsername, usernameError } from './auth';
  let username = $state('');
  let currentPassword = $state('');
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  let savedUsername = $derived($authentication.account?.username || '');
  $effect(() => {
    username = savedUsername;
  });
  async function save(event: SubmitEvent) {
    event.preventDefault();
    error = usernameError(username) || '';
    if (busy || error) return;
    busy = true;
    message = '';
    try {
      await changeUsername(currentPassword, username);
      currentPassword = '';
      message =
        'Username changed. Use the new name next time you sign in. Your records are unchanged.';
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not change username.';
    } finally {
      busy = false;
    }
  }
</script>

<form class="card" onsubmit={save}>
  <h2>Change username</h2>
  <label
    >New username <input
      type="text"
      name="username"
      autocomplete="username"
      autocapitalize="none"
      spellcheck="false"
      required
      maxlength="64"
      bind:value={username}
      disabled={busy}
    /></label
  >
  <label
    >Current password <input
      type="password"
      autocomplete="current-password"
      required
      bind:value={currentPassword}
      disabled={busy}
    /></label
  >
  <p>
    Use 1–64 ASCII letters, numbers, dots, underscores or hyphens. Your diary,
    goals, weights and Library stay with your account. You stay signed in.
  </p>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  <button
    class="action"
    type="submit"
    disabled={busy || username === savedUsername}
    >{busy ? 'Saving…' : 'Change username'}</button
  >
</form>
