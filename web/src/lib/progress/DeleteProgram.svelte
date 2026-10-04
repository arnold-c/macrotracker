<script lang="ts">
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';
  import { api } from '../api';
  let {
    id,
    label,
    onDeleted,
  }: { id: string; label: string; onDeleted: () => void | Promise<void> } =
    $props();
  let busy = $state(false);
  let error = $state('');
  async function remove() {
    if (busy || id === 'default') return;
    if (
      !confirm(
        `Delete ${label}? Its check-ins will be removed. Food and weight logs will be kept. The preceding program (or default maintenance program) will cover this interval, and its estimates and targets will be recalculated. Later programs keep their start dates.`,
      )
    )
      return;
    busy = true;
    error = '';
    try {
      await api(`/programs/${encodeURIComponent(id)}`, { method: 'DELETE' });
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not delete program';
      busy = false;
      return;
    }
    try {
      await onDeleted();
    } catch {
      error =
        'Program deleted, but the page could not refresh. Reload to see the updated history.';
    } finally {
      busy = false;
    }
  }
</script>

{#if id !== 'default'}
  <EditDeleteAction
    kind="delete"
    label={busy ? 'Deleting…' : 'Delete program'}
    disabled={busy}
    ariaLabel={`Delete ${label}`}
    onclick={remove}
  />
  {#if error}<p role="alert" class="error">{error}</p>{/if}
{/if}
