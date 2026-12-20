<script lang="ts">
  import { onMount } from 'svelte';
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';
  import {
    attentionLinks,
    checkTandoor,
    dismissTandoorUpdate,
    pullTandoor,
    reviewLink,
    tandoorLinks,
    tandoorStatus,
    type TandoorLinked,
    type TandoorStatus,
  } from './tandoor';

  let status = $state<TandoorStatus | null>(null);
  let links = $state<TandoorLinked[]>([]);
  let selected = $state<string[]>([]);
  let reviseHistory = $state(false);
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  const attention = $derived(attentionLinks(links));
  const changed = $derived(attention.filter((l) => l.state === 'changed'));
  const removed = $derived(attention.filter((l) => l.state === 'removed'));
  const pending = $derived(links.filter((l) => l.pending_update));

  async function load() {
    status = await tandoorStatus();
    if (status.connected) links = await tandoorLinks();
  }

  onMount(() => {
    load().catch(() => (error = 'Could not load Tandoor recipes.'));
  });

  async function run(action: () => Promise<string>) {
    busy = true;
    error = '';
    message = '';
    try {
      message = await action();
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Tandoor request failed';
    } finally {
      busy = false;
    }
  }

  const checkNow = () =>
    run(async () => {
      links = await checkTandoor();
      status = await tandoorStatus();
      return 'Checked every linked recipe.';
    });

  const pull = () =>
    run(async () => {
      const count = selected.length;
      links = await pullTandoor(selected, reviseHistory);
      selected = [];
      return `Pulled ${count} ${count === 1 ? 'update' : 'updates'} for review. Your recipes are unchanged until you approve each one.`;
    });

  function dismiss(link: TandoorLinked) {
    if (
      !link.pending_update ||
      !confirm(
        `Keep ${link.name} as it is? This Tandoor version is marked as seen; you are warned again only if it changes.`,
      )
    )
      return;
    const update = link.pending_update;
    void run(async () => {
      await dismissTandoorUpdate(update);
      links = await tandoorLinks();
      return `Kept ${link.name} unchanged.`;
    });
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
      {#if pending.length} · {pending.length} awaiting review{/if}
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
        These recipes changed in Tandoor since you accepted them. Your Library
        versions stay in use. Pull updates to review them.
      </p>
      <ul>
        {#each changed as link (link.food_id)}<li>
            <label
              ><input
                type="checkbox"
                value={link.food_id}
                bind:group={selected}
                disabled={busy}
              />
              {link.name}</label
            >
            {#if link.pending_update}
              <EditDeleteAction
                kind="edit"
                label="Review update"
                ariaLabel={`Review the Tandoor update for ${link.name}`}
                href={reviewLink(link.food_id, link.pending_update)}
              />
              <button
                type="button"
                class="quiet"
                disabled={busy}
                onclick={() => dismiss(link)}>Keep current</button
              >
            {/if}
          </li>{/each}
      </ul>
      <label
        ><input type="checkbox" bind:checked={reviseHistory} disabled={busy} /> Also
        update previous diary entries when an update is approved</label
      >
      <button
        type="button"
        disabled={busy || !selected.length}
        onclick={pull}>Pull selected updates</button
      >
    {/if}
    {#if removed.length}
      <h3>Removed from Tandoor</h3>
      <p>Your Library copies are kept.</p>
      <ul>
        {#each removed as link (link.food_id)}<li>{link.name}</li>{/each}
      </ul>
    {/if}
    <button type="button" class="quiet" disabled={busy} onclick={checkNow}
      >{busy ? 'Working…' : 'Check now'}</button
    >
    {#if message}<p role="status">{message}</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
  </details>
{/if}
