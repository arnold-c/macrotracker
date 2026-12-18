<script lang="ts">
  import { onMount } from 'svelte';
  import type { Snippet } from 'svelte';
  import {
    authentication,
    refreshSession,
    signIn,
    watchAuthentication,
  } from './auth';
  import AccountSettings from './AccountSettings.svelte';
  import { syncColourSchemes } from '../ui/theme';
  let { children }: { children: Snippet } = $props();
  // Colour schemes follow the account. Session checks (e.g. on focus) also
  // pick up changes made on another device.
  $effect(() => {
    const account = $authentication.account;
    if (account && !account.must_change_password)
      void syncColourSchemes(account.user_id);
  });
  let username = $state('');
  let password = $state('');
  let busy = $state(false);
  let error = $state('');
  onMount(() => {
    const stop = watchAuthentication();
    void refreshSession();
    return stop;
  });
  async function login(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    error = '';
    try {
      await signIn(username, password);
      password = '';
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not sign in.';
    } finally {
      busy = false;
    }
  }
</script>

{#if !$authentication.ready}
  <main class="auth-shell">
    <h1>Macro Tracker</h1>
    <p role="status">Checking your session…</p>
  </main>
{:else if !$authentication.account}
  <main class="auth-shell">
    <h1>Macro Tracker</h1>
    <p>Sign in to your personal diary.</p>
    {#if $authentication.error}
      <p role="alert" class="error">{$authentication.error}</p>
      <button onclick={() => refreshSession()}>Retry connection</button>
    {/if}
    <form class="card" onsubmit={login}>
      <label
        >Username <input
          type="text"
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
        >Password <input
          type="password"
          autocomplete="current-password"
          required
          bind:value={password}
          disabled={busy}
        /></label
      >
      {#if error}<p role="alert" class="error">{error}</p>{/if}
      <button class="action" type="submit" disabled={busy}
        >{busy ? 'Signing in…' : 'Sign in'}</button
      >
    </form>
  </main>
{:else if $authentication.account.must_change_password}
  <main class="auth-shell">
    <h1>Welcome, {$authentication.account.username}</h1>
    <AccountSettings />
  </main>
{:else}
  {@render children()}
{/if}

<style>
  .auth-shell {
    max-width: 32rem;
    margin: 0 auto;
    padding: 2rem 1rem;
  }
</style>
