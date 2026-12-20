<script lang="ts">
  import { onMount } from 'svelte';
  import {
    attentionLinks,
    checkTandoor,
    tandoorLinks,
    tandoorStatus,
    type TandoorLinked,
    type TandoorStatus,
  } from './tandoor';

  let status = $state<TandoorStatus | null>(null);
  let links = $state<TandoorLinked[]>([]);
  let busy = $state(false);
  let error = $state('');
  const attention = $derived(attentionLinks(links));
  const changed = $derived(attention.filter((l) => l.state === 'changed'));
  const removed = $derived(attention.filter((l) => l.state === 'removed'));

  async function load() {
    status = await tandoorStatus();
    if (status.connected) links = await tandoorLinks();
  }

  onMount(() => {
    load().catch(() => (error = 'Could not load Tandoor recipes.'));
  });

  async function checkNow() {
    busy = true;
    error = '';
    try {
      links = await checkTandoor();
      status = await tandoorStatus();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not check Tandoor';
    } finally {
      busy = false;
    }
  }

  function when(timestamp: string | null) {
    return timestamp ? new Date(timestamp).toLocaleString() : 'never';
  }
</script>

{#if status?.connected && links.length}
  <details class="card tandoor-changes" open={attention.length > 0}>
    <summary>
      Tandoor: {links.length} linked
      {links.length === 1 ? 'recipe' : 'recipes'}
      {#if changed.length} · {changed.length} changed{/if}
      {#if removed.length} · {removed.length} removed{/if}
    </summary>
    <p>
      Last checked {when(status.checked_at)}.
      {status.watch
        ? 'Checked daily.'
        : 'Daily checks are off; turn them on in Settings → Tandoor.'}
    </p>
    {#if status.check_error}<p class="error" role="alert">
        {status.check_error}
      </p>{/if}
    {#if changed.length}
      <h3>Changed in Tandoor</h3>
      <p>
        These recipes changed in Tandoor since you imported them. Your Library
        versions are unchanged.
      </p>
      <ul>
        {#each changed as link (link.food_id)}<li>{link.name}</li>{/each}
      </ul>
    {/if}
    {#if removed.length}
      <h3>Removed from Tandoor</h3>
      <p>Your Library copies are kept.</p>
      <ul>
        {#each removed as link (link.food_id)}<li>{link.name}</li>{/each}
      </ul>
    {/if}
    <button type="button" class="quiet" disabled={busy} onclick={checkNow}
      >{busy ? 'Checking…' : 'Check now'}</button
    >
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </details>
{/if}
