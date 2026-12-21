<script lang="ts">
  import { onMount } from 'svelte';
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';
  import {
    attentionLinks,
    checkTandoor,
    dismissTandoorUpdate,
    pullTandoor,
    queuedImportLink,
    reviewLink,
    skipTandoorImport,
    tandoorImports,
    tandoorLinks,
    tandoorStatus,
    type QueuedImport,
    type TandoorLinked,
    type TandoorStatus,
  } from './tandoor';

  let status = $state<TandoorStatus | null>(null);
  let links = $state<TandoorLinked[]>([]);
  let queued = $state<QueuedImport[]>([]);
  /** Long queues are reviewed from the top; the rest are counted. */
  const shownQueue = 50;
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
    if (!status.connected) return;
    [links, queued] = await Promise.all([
      tandoorLinks(),
      tandoorImports().then((queue) => queue.queued),
    ]);
  }

  function skip(item: QueuedImport) {
    void run(async () => {
      await skipTandoorImport(item.tandoor_id);
      queued = queued.filter((q) => q.tandoor_id !== item.tandoor_id);
      return `Skipped ${item.name}. Requeue skipped recipes in Settings → Tandoor.`;
    });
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

{#if status?.connected && (links.length || queued.length)}
  <details
    class="card tandoor-changes"
    open={attention.length > 0 || queued.length > 0}
  >
    <summary>
      Tandoor: {links.length} linked
      {links.length === 1 ? 'recipe' : 'recipes'}
      {#if queued.length} · {queued.length} to import{/if}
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
    {#if queued.length}
      <h3>To import from Tandoor</h3>
      <p>
        Review opens the usual import review with Tandoor's current version.
        Nothing is saved until you save it.
      </p>
      <ul>
        {#each queued.slice(0, shownQueue) as item (item.tandoor_id)}<li>
            {item.name}
            <EditDeleteAction
              kind="edit"
              label="Review"
              ariaLabel={`Review the Tandoor recipe ${item.name}`}
              href={queuedImportLink(item.tandoor_id)}
            />
            <button
              type="button"
              class="quiet"
              disabled={busy}
              onclick={() => skip(item)}>Skip</button
            >
          </li>{/each}
      </ul>
      {#if queued.length > shownQueue}<p>
          and {queued.length - shownQueue} more.
        </p>{/if}
    {/if}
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
