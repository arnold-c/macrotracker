<script lang="ts">
  import { json } from '$lib/api';
  import { onMount } from 'svelte';
  import { api } from '../api';
  import { diaryQueue } from './diary-queue';
  import { portionLabel } from '../foods/portions';
  import PortionPicker from '../foods/PortionPicker.svelte';
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';

  let {
    date,
    onLogged,
  }: { date: string; onLogged?: (complete: boolean) => void | Promise<void> } =
    $props();
  let expanded = $state<string[]>([]);
  let error = $state('');
  const items = $derived(
    $diaryQueue.items.filter((item) => item.local_date === date),
  );
  onMount(() => {
    try {
      diaryQueue.hydrate(sessionStorage);
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Could not restore the food queue';
    }
  });
  function update(id: string, portionId: string, quantity: number) {
    try {
      diaryQueue.update(id, portionId, quantity);
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not save the queue';
    }
  }
  function remove(id: string) {
    try {
      diaryQueue.remove(id);
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not save the queue';
    }
  }
  async function log(event: SubmitEvent) {
    event.preventDefault();
    error = '';
    try {
      await diaryQueue.commit(date, (draft) =>
        api('/diary', {
          method: 'POST',
          ...json(draft),
        }),
      );
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not log queued foods';
    }
    // Refresh the diary even if only part of the queue succeeded.
    await onLogged?.(!error);
  }
</script>

{#if items.length || error}
  <section class="card" aria-label="Queued foods">
    <h2>Queue for {date} · {items.length}</h2>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <form onsubmit={log}>
      <fieldset disabled={$diaryQueue.busy}>
        {#each items as item (item.id)}
          {@const portion = item.portions.find((p) => p.id === item.portion_id)}
          <section class="queued-food">
            <strong>{item.name}</strong>
            {#if item.brand}<small>{item.brand}</small>{/if}
            <p>
              {item.quantity}
              {portion && ['1g', '1oz'].includes(portion.id)
                ? portionLabel(portion)
                : `× ${portion?.name ?? 'Choose a serving'}`} · {new Date(
                item.eaten_at,
              ).toLocaleTimeString([], {
                hour: 'numeric',
                minute: '2-digit',
                timeZone: item.time_zone,
              })}
            </p>
            <div class="queue-actions">
              <EditDeleteAction
                kind="edit"
                label={expanded.includes(item.id) ? 'Hide' : 'Edit'}
                ariaLabel={`${expanded.includes(item.id) ? 'Hide' : 'Edit'} amount / serving of ${item.name}`}
                expanded={expanded.includes(item.id)}
                controls={`queue-edit-${item.id}`}
                onclick={() =>
                  (expanded = expanded.includes(item.id)
                    ? expanded.filter((id) => id !== item.id)
                    : [...expanded, item.id])}
              />
              <EditDeleteAction
                kind="delete"
                ariaLabel={`Remove ${item.name} from queue`}
                onclick={() => remove(item.id)}
              />
            </div>
            {#if expanded.includes(item.id)}
              <div id={`queue-edit-${item.id}`}>
                <PortionPicker
                  portions={item.portions}
                  portionId={item.portion_id}
                  quantity={item.quantity}
                  group={`queue-${item.id}`}
                  onChange={(portionId, quantity) =>
                    update(item.id, portionId, quantity)}
                />
              </div>
            {/if}
          </section>
        {/each}
        <div class="queue-actions">
          <button class="action" type="submit" disabled={!items.length}
            >{$diaryQueue.busy ? 'Logging…' : 'Log queued foods'}</button
          >
          <a href={`/foods?date=${encodeURIComponent(date)}`}>Add more food</a>
          <a href={`/scan?date=${encodeURIComponent(date)}`}>Scan barcode</a>
        </div>
      </fieldset>
    </form>
  </section>
{/if}

<style>
  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    min-width: 0;
  }
  .queued-food {
    border-bottom: 1px solid var(--hairline);
    padding: 0.75rem 0;
  }
  small {
    display: block;
  }
  .queue-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    margin: 0.5rem 0;
  }
</style>
