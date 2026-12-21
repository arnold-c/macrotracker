<script lang="ts">
  import { onMount } from 'svelte';
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';
  import TandoorBulkImport from './TandoorBulkImport.svelte';
  import {
    connectTandoor,
    connectionInput,
    disconnectTandoor,
    setTandoorWatch,
    tandoorStatus,
    type TandoorStatus,
  } from './tandoor';

  let status = $state<TandoorStatus | null>(null);
  let baseUrl = $state('');
  let token = $state('');
  let busy = $state(false);
  let error = $state('');
  let message = $state('');

  function show(next: TandoorStatus) {
    status = next;
    baseUrl = next.base_url ?? '';
    token = '';
  }

  onMount(() => {
    tandoorStatus()
      .then(show)
      .catch(() => (error = 'Could not load the Tandoor connection.'));
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!status || busy) return;
    busy = true;
    error = '';
    message = '';
    try {
      show(
        await connectTandoor(connectionInput(baseUrl, token, status.watch)),
      );
      message = 'Connected. Tandoor accepted the token.';
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not connect to Tandoor';
    } finally {
      busy = false;
    }
  }

  async function changeWatch(event: Event) {
    const watch = (event.currentTarget as HTMLInputElement).checked;
    busy = true;
    error = '';
    message = '';
    try {
      status = await setTandoorWatch(watch);
      message = watch
        ? 'Linked recipes are checked daily. Changes are shown in Library → Recipes.'
        : 'Daily checks are off.';
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not change daily checks';
    } finally {
      busy = false;
    }
  }

  async function disconnect() {
    if (
      busy ||
      !confirm(
        'Disconnect Tandoor? The saved token is deleted; imported recipes stay in your Library.',
      )
    )
      return;
    busy = true;
    error = '';
    message = '';
    try {
      await disconnectTandoor();
      show(await tandoorStatus());
      message = 'Tandoor disconnected.';
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not disconnect Tandoor';
    } finally {
      busy = false;
    }
  }
</script>

<section class="card" aria-label="Tandoor connection">
  <h2>Tandoor recipes</h2>
  <p>
    Import recipes from your own Tandoor instance. Imported recipes are reviewed
    before saving, like other recipe imports.
  </p>
  {#if status && !status.available}
    <p role="status">
      Tandoor connections are unavailable until the server administrator sets
      TRACKER_AI_VAULT_KEY, which encrypts saved tokens.
    </p>
  {:else if status}
    <form onsubmit={save}>
      <label
        >Tandoor address (HTTPS) <input
          type="url"
          required
          pattern="https://.*"
          maxlength="512"
          bind:value={baseUrl}
          placeholder="https://recipes.example.com"
        /></label
      >
      <label
        >API token <input
          type="password"
          autocomplete="off"
          required={!status.connected}
          maxlength="256"
          bind:value={token}
          placeholder={status.connected
            ? 'Leave blank to keep the saved token'
            : 'tda_…'}
        /></label
      >
      <p>
        Create a token with read scope in Tandoor under Settings → API. It is
        encrypted on the server and never shown again.
      </p>
      <button type="submit" disabled={busy}
        >{busy ? 'Checking…' : status.connected ? 'Save and test' : 'Connect'}</button
      >
    </form>
    {#if status.connected}
      <p>Connected to {status.base_url}.</p>
      <label
        ><input
          type="checkbox"
          checked={status.watch}
          disabled={busy}
          onchange={changeWatch}
        /> Check imported recipes for changes daily</label
      >
      <p>
        Checks only warn in Library → Recipes. Your recipes and diary are never
        changed automatically.
      </p>
      <TandoorBulkImport />
      {#if status.check_error}<p class="error" role="alert">
          Last check failed: {status.check_error}
        </p>{/if}
      <EditDeleteAction
        kind="delete"
        label="Disconnect"
        ariaLabel="Disconnect Tandoor"
        onclick={disconnect}
      />
    {/if}
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
</section>
