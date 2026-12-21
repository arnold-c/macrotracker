<script lang="ts">
  import { onMount } from 'svelte';
  import {
    hostList,
    privateHosts,
    savePrivateHosts,
    type PrivateHosts,
  } from './tandoor';

  let saved = $state<PrivateHosts | null>(null);
  let text = $state('');
  let busy = $state(false);
  let error = $state('');
  let message = $state('');

  function show(next: PrivateHosts) {
    saved = next;
    text = next.hosts.join('\n');
  }

  onMount(() => {
    privateHosts()
      .then(show)
      .catch(() => (error = 'Could not load allowed Tandoor hosts.'));
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!saved || busy) return;
    busy = true;
    error = '';
    message = '';
    try {
      show(await savePrivateHosts(hostList(text)));
      message = 'Allowed hosts saved. They apply to the next Tandoor request.';
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not save allowed hosts';
    } finally {
      busy = false;
    }
  }
</script>

<section class="card" aria-label="Tandoor private hosts">
  <h2>Tandoor on private networks</h2>
  <p>
    By default, a user's Tandoor address must resolve to a public IP address,
    so accounts on this server cannot use it to reach other machines on its
    network. List host names that may resolve to private addresses, such as a
    Caddy name that points to a local IP or a LAN-only Tandoor. Only exact host
    names match; subdomains are not included.
  </p>
  {#if saved}
    <form onsubmit={save}>
      <label
        >Allowed host names (one per line) <textarea
          rows="4"
          bind:value={text}
          placeholder="recipes.example.com"
          spellcheck="false"
          autocapitalize="off"
        ></textarea></label
      >
      <button type="submit" disabled={busy}
        >{busy ? 'Saving…' : 'Save allowed hosts'}</button
      >
    </form>
    {#if saved.environment.length}
      <p>
        Also allowed by the server's TRACKER_TANDOOR_PRIVATE_HOSTS setting
        (change it in the server environment):
      </p>
      <ul>
        {#each saved.environment as host (host)}<li>{host}</li>{/each}
      </ul>
    {/if}
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
</section>
