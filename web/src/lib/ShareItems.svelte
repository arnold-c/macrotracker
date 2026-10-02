<script lang="ts">
  import { Share2 } from '@lucide/svelte';
  import { api } from './api';
  import type { ShareItem, Recipient, Delivery } from './sharing';

  let { items, disabled = false }: { items: ShareItem[]; disabled?: boolean } =
    $props();
  let dialog = $state<HTMLDialogElement>();
  let open = $state(false);
  let sharingItems = $state<ShareItem[]>([]);
  let recipients = $state<Recipient[]>([]);
  let chosen = $state<string[]>([]);
  let includePhotos = $state(false);
  let busy = $state(false);
  let loading = $state(false);
  let error = $state('');
  let deliveries = $state<Delivery[] | null>(null);
  let recipientRequest = 0;
  $effect(() => {
    if (open && dialog && !dialog.open) dialog.showModal();
  });

  async function show() {
    if (disabled || !items.length || open) return;
    sharingItems = items.map((item) => ({ ...item }));
    chosen = [];
    includePhotos = false;
    error = '';
    deliveries = null;
    recipients = [];
    open = true;
    loading = true;
    const request = ++recipientRequest;
    try {
      const users = await api<Recipient[]>('/sharing/recipients');
      if (open && request === recipientRequest) recipients = users;
    } catch (cause) {
      if (open && request === recipientRequest)
        error = cause instanceof Error ? cause.message : 'Could not load users';
    } finally {
      if (request === recipientRequest) loading = false;
    }
  }
  function close() {
    if (!busy) {
      dialog?.close();
      open = false;
    }
  }
  async function share() {
    if (busy || !chosen.length || deliveries) return;
    busy = true;
    error = '';
    try {
      deliveries = await api<Delivery[]>('/sharing', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          food_ids: sharingItems.map((item) => item.id),
          recipient_ids: chosen,
          include_photos: includePhotos,
        }),
      });
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not share items';
    } finally {
      busy = false;
    }
  }
</script>

<button
  type="button"
  class="icon-action"
  disabled={disabled || !items.length}
  onclick={show}
  aria-haspopup="dialog"
  aria-label="Share selected foods and recipes"
>
  <Share2 size={18} strokeWidth={1.5} aria-hidden="true" />
  <span class="icon-label" data-label="Share">Share</span>
</button>
<dialog
  bind:this={dialog}
  aria-labelledby="share-title"
  oncancel={(event) => {
    if (busy) event.preventDefault();
  }}
  onclose={() => {
    open = false;
  }}
>
  <h2 id="share-title">Share foods &amp; recipes</h2>
  {#if open}
    <p>{sharingItems.map((item) => item.name).join(', ')}</p>
    <p>
      Independent copies are added directly to the recipients’ Library,
      including personal ingredients and nested recipes. Catalogue foods keep
      shared references. No diary history or favourites are shared.
    </p>
    {#if loading}<p role="status">Loading users…</p>
    {:else if !deliveries}
      {#if recipients.length}
        <fieldset disabled={busy}>
          <legend>Share with</legend>
          {#each recipients as recipient (recipient.id)}
            <label class="recipient"
              ><input
                type="checkbox"
                value={recipient.id}
                bind:group={chosen}
                disabled={chosen.length >= 20 && !chosen.includes(recipient.id)}
              />
              {recipient.username}</label
            >
          {/each}
        </fieldset>
        <label class="photos"
          ><input
            type="checkbox"
            bind:checked={includePhotos}
            disabled={busy}
          /> Include attached cookbook photos (also in nested recipes)</label
        >
        <p class="note">
          Already shared items are skipped with a warning. Existing ingredient
          copies are reused without overwriting recipient edits. Photos are not
          added to a previously shared copy.
        </p>
      {:else if !error}<p>No other enabled users are available.</p>{/if}
    {/if}
    {#if deliveries}
      <div role="status">
        {#each deliveries as delivery (delivery.recipient.id)}
          <section class="delivery">
            <h3>{delivery.recipient.username}</h3>
            <p>
              Added {delivery.copied.length} Library {delivery.copied.length ===
              1
                ? 'item'
                : 'items'} (including dependencies).
            </p>
            {#if delivery.skipped.length}
              <p class="warning">
                Already shared — skipped without overwriting: {delivery.skipped
                  .map((item) => item.name)
                  .join(', ')}. Existing ingredient copies were reused where
                needed.
              </p>
            {/if}
          </section>
        {/each}
      </div>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="actions">
      <button type="button" disabled={busy} onclick={close}
        >{deliveries ? 'Done' : 'Cancel'}</button
      >
      {#if !deliveries}<button
          type="button"
          class="action"
          disabled={busy || loading || !chosen.length}
          onclick={share}>{busy ? 'Sharing…' : 'Share copies'}</button
        >{/if}
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(34rem, calc(100vw - 2rem));
    max-height: calc(100dvh - 2rem);
    overflow: auto;
    border: 1px solid var(--ink);
    background: var(--paper);
    color: var(--ink);
    padding: 1.5rem;
  }
  dialog::backdrop {
    background: #0008;
  }
  h2 {
    margin-top: 0;
  }
  fieldset {
    max-height: 35dvh;
    overflow: auto;
  }
  .recipient {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.5rem;
    overflow-wrap: anywhere;
  }
  .photos {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin-top: 1rem;
  }
  .note {
    font-size: 0.85rem;
    color: var(--ink-soft);
  }
  .delivery {
    border-top: 1px solid var(--ink);
  }
  .warning {
    border-left: 3px solid #d9730d;
    padding-left: 0.75rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.75rem;
  }
</style>
