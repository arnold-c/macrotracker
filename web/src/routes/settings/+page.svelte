<script lang="ts">
  import { onMount } from 'svelte';

  interface FoodRow {
    date: string; time: string; name: string; serving: string;
    quantity: number; grams_per_serving: number; nutrients: Record<string, number>;
  }
  interface WeightRow { date: string; kg: number }
  interface Preview {
    zone: string; rows: FoodRow[]; weights: WeightRow[]; skipped: number; workbook: number[] | null;
  }
  interface ImportResult {
    profile: boolean; goal: boolean; weigh_ins: number; incomplete_days: number;
    targets: number; entries: number; foods: number; skipped: number;
  }
  let workbook = $state<File | null>(null);
  let foodLog = $state<File | null>(null);
  let backupFile = $state<File | null>(null);
  let zone = $state('');
  let busy = $state(false);
  let preview = $state<Preview | null>(null);
  let result = $state<ImportResult | null>(null);
  let error = $state('');
  let message = $state('');
  let page = $state(0);
  const pageSize = 50;

  onMount(() => { zone = Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'; });

  async function inspect(event: SubmitEvent) {
    event.preventDefault();
    if (!workbook && !foodLog) return;
    busy = true; error = ''; message = ''; result = null; preview = null;
    const form = new FormData();
    if (workbook) form.append('workbook', workbook);
    if (foodLog) { form.append('food_log', foodLog); form.append('zone', zone); }
    try {
      const response = await fetch('/api/v1/import/macrofactor/preview', { method: 'POST', body: form });
      if (!response.ok) throw new Error(await response.text() || `Preview failed (${response.status})`);
      preview = await response.json() as Preview;
      page = 0;
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Preview failed'; }
    finally { busy = false; }
  }

  async function confirmImport() {
    if (!preview) return;
    busy = true; error = '';
    try {
      const response = await fetch('/api/v1/import/macrofactor/confirm', {
        method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(preview)
      });
      if (!response.ok) throw new Error(await response.text() || `Import failed (${response.status})`);
      result = await response.json() as ImportResult;
      preview = null;
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Import failed'; }
    finally { busy = false; }
  }

  async function restoreData() {
    if (!backupFile) return;
    if (prompt('Restore adds the backup records without replacing existing data. Conflicting records will stop the restore. Type RESTORE to continue:') !== 'RESTORE') return;
    busy = true; error = ''; message = '';
    try {
      const backup = JSON.parse(await backupFile.text());
      const response = await fetch('/api/v1/data/restore', {
        method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ backup, confirmation: 'RESTORE' })
      });
      if (!response.ok) throw new Error(await response.text() || `Restore failed (${response.status})`);
      const restored = await response.json() as { rows: number };
      message = `Restored ${restored.rows} records. Reference foods were not changed.`;
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Restore failed'; }
    finally { busy = false; }
  }

  async function resetData() {
    if (prompt('This permanently deletes your diary, weights, goals, custom foods and recipes. Download a backup first. Type RESET to continue:') !== 'RESET') return;
    busy = true; error = ''; message = '';
    try {
      const response = await fetch('/api/v1/data/reset', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ confirmation: 'RESET' }) });
      if (!response.ok) throw new Error(await response.text() || `Reset failed (${response.status})`);
      preview = null; result = null;
      message = 'Your user data has been reset. Reference foods were kept.';
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Reset failed'; }
    finally { busy = false; }
  }
</script>

<svelte:head><title>Settings · Fitness Tracker</title></svelte:head>
<main>
  <header><h1>Settings</h1><a href="/">Diary</a></header>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  <section class="card">
    <h2>Export history</h2>
    <p>Download your user-owned data. JSON is restorable here; the CSV ZIP contains one table per file for spreadsheet use. Reference food catalogues are not included.</p>
    <a class="action" href="/api/v1/data/export" download="fitness-tracker-backup.json">Download JSON backup</a>
    <a class="action" href="/api/v1/data/export/csv" download="fitness-tracker-csv-backup.zip">Download CSV tables (ZIP)</a>
  </section>
  <section class="card">
    <h2>Restore JSON backup</h2>
    <p>Restore adds data from a backup for this user. It will reject conflicting records, without replacing existing data. Import the reference food catalogues first if the backup uses them.</p>
    <label>Backup (.json) <input type="file" accept=".json,application/json" onchange={(e) => backupFile = e.currentTarget.files?.[0] ?? null} /></label>
    <button class="action" disabled={busy || !backupFile} onclick={restoreData}>Restore backup…</button>
  </section>
  <form class="card" onsubmit={inspect}>
    <h2>Import MacroFactor history</h2>
    <p>Choose the workbook for weight, profile, goal and targets; choose the food-log CSV for diary entries. Files are parsed for review first, not imported automatically.</p>
    <label>MacroFactor workbook (.xlsx) <input type="file" accept=".xlsx" onchange={(e) => { workbook = e.currentTarget.files?.[0] ?? null; preview = null; }} /></label>
    <label>Food log (.csv) <input type="file" accept=".csv" onchange={(e) => { foodLog = e.currentTarget.files?.[0] ?? null; preview = null; }} /></label>
    <label>Time zone used for food log <input type="text" required={!!foodLog} bind:value={zone} placeholder="America/Toronto" /></label>
    <p>CSV timestamps have no time zone. Use the zone where you recorded them. Limit: 32 MB total.</p>
    <button class="action" type="submit" disabled={busy || (!workbook && !foodLog)}>{busy ? 'Working…' : 'Preview import'}</button>
  </form>
  {#if preview}
    <section class="card" aria-label="Import preview">
      <h2>Review before importing</h2>
      <p>{preview.rows.length} food entries, {preview.weights.length} weigh-ins, {preview.skipped} invalid food rows skipped. Workbook profile, goal, day flags and targets will also be imported if present.</p>
      <p>Review and edit the table below. Remove any rows you do not want to import. Changes are only saved when you press Confirm import.</p>
      {#if preview.weights.length}
        <h3>Weigh-ins</h3>
        <div class="table-scroll"><table><thead><tr><th>Date</th><th>kg</th><th></th></tr></thead><tbody>
          {#each preview.weights as weight, i}<tr>
            <td><input aria-label={`Weight date ${i + 1}`} type="date" bind:value={weight.date} /></td>
            <td><input aria-label={`Weight kg ${i + 1}`} type="number" min="0.01" step="any" bind:value={weight.kg} /></td>
            <td><button class="quiet" onclick={() => preview!.weights.splice(i, 1)}>Remove</button></td>
          </tr>{/each}
        </tbody></table></div>
      {/if}
      {#if preview.rows.length}
        <h3>Food entries</h3>
        <p>Rows {page * pageSize + 1}–{Math.min((page + 1) * pageSize, preview.rows.length)} of {preview.rows.length}</p>
        <div class="table-scroll"><table><thead><tr><th>Date</th><th>Time</th><th>Food</th><th>Serving</th><th>Qty</th><th>g / serving</th><th>kcal</th><th></th></tr></thead><tbody>
          {#each preview.rows.slice(page * pageSize, (page + 1) * pageSize) as row, offset}
            {@const i = page * pageSize + offset}
            <tr>
              <td><input aria-label={`Food date ${i + 1}`} type="date" bind:value={row.date} /></td>
              <td><input aria-label={`Food time ${i + 1}`} type="time" bind:value={row.time} /></td>
              <td><input aria-label={`Food name ${i + 1}`} bind:value={row.name} /></td>
              <td><input aria-label={`Serving ${i + 1}`} bind:value={row.serving} /></td>
              <td><input aria-label={`Quantity ${i + 1}`} type="number" min="0.01" step="any" bind:value={row.quantity} /></td>
              <td><input aria-label={`Grams per serving ${i + 1}`} type="number" min="0.01" step="any" bind:value={row.grams_per_serving} /></td>
              <td><input aria-label={`Calories ${i + 1}`} type="number" min="0" step="any" bind:value={row.nutrients['Calories (kcal)']} /></td>
              <td><button class="quiet" onclick={() => { preview!.rows.splice(i, 1); if (page * pageSize >= preview!.rows.length) page = Math.max(0, page - 1); }}>Remove</button></td>
            </tr>
          {/each}
        </tbody></table></div>
        <nav aria-label="Preview pages"><button disabled={page === 0} onclick={() => page--}>Previous</button> <button disabled={(page + 1) * pageSize >= preview.rows.length} onclick={() => page++}>Next</button></nav>
        <p>Other nutrient totals are preserved from the CSV. Review detailed nutrients in your export before confirming.</p>
      {/if}
      <button class="action" disabled={busy} onclick={confirmImport}>Confirm import</button>
      <button class="quiet" disabled={busy} onclick={() => preview = null}>Cancel</button>
    </section>
  {/if}
  {#if result}
    <section class="card" role="status">
      <h2>Import finished</h2>
      <p>{result.entries} food entries, {result.foods} foods, {result.weigh_ins} weigh-ins and {result.targets} historical targets processed. {result.skipped} food rows skipped.</p>
      <p>Profile {result.profile ? 'added' : 'unchanged'} · Goal {result.goal ? 'added' : 'unchanged'} · {result.incomplete_days} incomplete-day flags processed.</p>
      <p><a href="/">View diary</a> · <a href="/weight">View weight history</a></p>
    </section>
  {/if}
  <section class="card">
    <h2>Reset data</h2>
    <p>Reset permanently removes your user data, including imported history, custom foods, recipes, goals and diary. CNF, USDA and Open Food Facts reference foods remain.</p>
    <button class="quiet" disabled={busy} onclick={resetData}>Reset my data…</button>
  </section>
</main>

<style>
  .table-scroll { overflow-x: auto; max-height: 28rem; overflow-y: auto; }
  table { border-collapse: collapse; width: 100%; }
  td, th { padding: .3rem; border-bottom: 1px solid #aaa5; text-align: left; }
  td input { min-width: 5rem; max-width: 11rem; }
</style>
