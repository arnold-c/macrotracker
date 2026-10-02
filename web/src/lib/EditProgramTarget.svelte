<script lang="ts">
  import EditDeleteAction from './EditDeleteAction.svelte';
  import { api } from './api';
  let {
    id,
    targetKg,
    unit,
    onSaved,
  }: {
    id: string;
    targetKg: number | null;
    unit: 'kg' | 'lb';
    onSaved: (kg: number) => void;
  } = $props();
  let editing = $state(false);
  let draftKg = $state<number | null>(null);
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  let factor = $derived(unit === 'lb' ? 2.2046226218 : 1);
  let draft = $derived(draftKg === null ? undefined : draftKg * factor);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (draftKg === null || !Number.isFinite(draftKg) || draftKg <= 0) {
      error = 'Enter a target weight greater than zero.';
      return;
    }
    const kg = draftKg;
    busy = true;
    error = '';
    message = '';
    try {
      await api<void>(`/programs/${encodeURIComponent(id)}/target-weight`, {
        method: 'PUT',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ target_weight_kg: kg }),
      });
      onSaved(kg);
      editing = false;
      message =
        'Target weight saved. Program dates, rate, prior and check-ins are unchanged.';
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not save target weight';
    } finally {
      busy = false;
    }
  }
</script>

{#if id !== 'default'}
  {#if editing}
    <form onsubmit={save}>
      <label
        >Target weight ({unit})
        <input
          type="number"
          min="0.1"
          step="any"
          required
          disabled={busy}
          value={draft}
          oninput={(event) => {
            const value = event.currentTarget.valueAsNumber;
            draftKg = Number.isFinite(value) ? value / factor : null;
          }}
        /></label
      >
      <button class="action" type="submit" disabled={busy}
        >{busy ? 'Saving…' : 'Save target weight'}</button
      >
      <button
        type="button"
        disabled={busy}
        onclick={() => {
          editing = false;
          error = '';
        }}>Cancel</button
      >
    </form>
  {:else}
    <EditDeleteAction
      kind="edit"
      label="Edit target weight"
      onclick={() => {
        draftKg = targetKg;
        editing = true;
        error = '';
        message = '';
      }}
    />
  {/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
{/if}
