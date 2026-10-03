<script lang="ts">
  import { json } from '../api';
  let busy = $state(false);
  let error = $state('');
  let message = $state('');

  async function resetData() {
    if (
      prompt(
        'This permanently deletes your diary, weights, goals, custom foods and recipes. Download a backup first. Type RESET to continue:',
      ) !== 'RESET'
    )
      return;
    busy = true;
    error = '';
    message = '';
    try {
      const response = await fetch('/api/v1/data/reset', {
        method: 'POST',
        ...json({ confirmation: 'RESET' }),
      });
      if (!response.ok)
        throw new Error(
          (await response.text()) || `Reset failed (${response.status})`,
        );
      message = 'Your user data has been reset. Reference foods were kept.';
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Reset failed';
    } finally {
      busy = false;
    }
  }
</script>

{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if message}<p role="status">{message}</p>{/if}
    <section class="card">
      <h2>Reset data</h2>
      <p>
        Reset permanently removes your user data, including imported history,
        custom foods, recipes, goals and diary. CNF, USDA and Open Food Facts
        reference foods remain.
      </p>
      <button class="quiet" disabled={busy} onclick={resetData}
        >Reset my data…</button
      >
    </section>
