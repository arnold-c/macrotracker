<script lang="ts">
  import { onMount } from 'svelte';
  import {
    bulkImportMessage,
    bulkImportTandoor,
    requeueSkippedImports,
    tandoorImports,
    type ImportQueue,
  } from './tandoor';

  let queue = $state<ImportQueue | null>(null);
  let busy = $state(false);
  let error = $state('');
  let message = $state('');

  onMount(() => {
    tandoorImports()
      .then((next) => (queue = next))
      .catch(() => (error = 'Could not load queued Tandoor recipes.'));
  });

  async function run(action: () => Promise<ImportQueue>, done: (q: ImportQueue) => string) {
    busy = true;
    error = '';
    message = '';
    try {
      queue = await action();
      message = done(queue);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Tandoor request failed';
    } finally {
      busy = false;
    }
  }

  const importAll = () => run(bulkImportTandoor, bulkImportMessage);
  const requeue = () =>
    run(requeueSkippedImports, (q) => `${q.queued.length} recipes are waiting for review.`);
</script>

<section aria-label="Import all Tandoor recipes">
  <h3>Import all recipes</h3>
  <p>
    Queue every Tandoor recipe that is not yet in your Library. Review them one
    at a time in Library → Recipes; nothing is saved until you save each one.
  </p>
  <button type="button" disabled={busy} onclick={importAll}
    >{busy ? 'Working…' : 'Import all from Tandoor'}</button
  >
  {#if queue?.queued.length}
    <p>
      <a href="/library/recipes"
        >Review {queue.queued.length} queued {queue.queued.length === 1
          ? 'recipe'
          : 'recipes'}</a
      >
    </p>
  {/if}
  {#if queue?.skipped}
    <button type="button" class="quiet" disabled={busy} onclick={requeue}
      >Requeue {queue.skipped} skipped</button
    >
  {/if}
  {#if message}<p role="status">{message}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>
