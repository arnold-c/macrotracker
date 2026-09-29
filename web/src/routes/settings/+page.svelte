<script lang="ts">
  import AppHeader from '$lib/AppHeader.svelte';
  import SettingsTabs from '$lib/SettingsTabs.svelte';
  import { page as route } from '$app/state';
  import { onMount } from 'svelte';
  import { api } from '$lib/api';
  import type { WeekStart } from '$lib/diary-calendar';
  let weekStart = $state<WeekStart>('monday');
  let weightUnit = $state('kg');
  let preferenceError = $state('');
  async function saveWeekStart() {
    preferenceError = '';
    try { await api('/preferences', { method: 'PUT', headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ weight_unit: weightUnit, week_start: weekStart }) }); }
    catch { preferenceError = 'Could not save week preference'; }
  }

  interface FoodRow {
    date: string; time: string; name: string; serving: string;
    quantity: number; grams_per_serving: number; nutrients: Record<string, number>;
  }
  interface WeightRow { date: string; kg: number }
  interface LibraryRow { name: string; recipe: boolean; grams: number | null; servings: number; serving: string; notes: string; nutrients: Record<string, number> }
  interface Preview {
    zone: string; rows: FoodRow[]; weights: WeightRow[]; skipped: number; workbook: number[] | null;
    library: LibraryRow[];
  }
  interface ImportResult {
    profile: boolean; goal: boolean; weigh_ins: number; incomplete_days: number;
    targets: number; entries: number; foods: number; skipped: number; library_foods: number;
  }
  type Choice = 'keep' | 'replace';
  interface TableStats { new: number; identical: number; replaced: number; kept: number; skipped: number }
  interface Conflict {
    id: string; table: string; label: string; replaceable: boolean; differing: string[];
    existing: Record<string, unknown>; incoming: Record<string, unknown>;
  }
  interface RestoreReport {
    tables: Record<string, TableStats>; conflicts: Conflict[]; conflict_total: number; unresolved: number;
  }
  type Provider = 'openai' | 'openrouter' | 'anthropic' | 'gemini';
  interface AiKey { id: string; provider: Provider; created_at: string; last_used: string | null; expires_on: string | null }
  interface AiStatus { keys: AiKey[]; active_id: string | null; model: string; persistent: boolean }
  const defaultModels: Record<Provider, string> = {
    openai: 'gpt-4o-mini', openrouter: 'deepseek/deepseek-v4.1-flash',
    anthropic: 'claude-3-5-haiku-latest', gemini: 'gemini-2.0-flash'
  };
  let aiKey = $state('');
  let aiProvider = $state<Provider>('openai');
  let aiExpiry = $state('');
  let aiStatus = $state<AiStatus>({ keys: [], active_id: null, model: 'gpt-4o-mini', persistent: false });
  let selectedKey = $state('');
  let selectedProvider = $state<Provider>('openai');
  let selectedModel = $state('gpt-4o-mini');
  let credentialsForProvider = $derived(aiStatus.keys.filter((key) => key.provider === selectedProvider));
  let activeCredential = $derived(aiStatus.keys.find((key) => key.id === aiStatus.active_id));
  let aiBusy = $state(false);
  let aiError = $state('');
  let aiMessage = $state('');
  let workbook = $state<File | null>(null);
  let foodLog = $state<File | null>(null);
  let backupFile = $state<File | null>(null);
  let zone = $state('');
  // The parsed backup can be tens of megabytes; keep it out of deep reactivity.
  let backupData = $state.raw<unknown>(null);
  let restorePreview = $state<RestoreReport | null>(null);
  let choices = $state<Record<string, Choice>>({});
  let defaultChoice = $state<Choice | ''>('');
  let busy = $state(false);
  let preview = $state<Preview | null>(null);
  let result = $state<ImportResult | null>(null);
  let error = $state('');
  let message = $state('');
  let page = $state(0);
  const pageSize = 50;
  let section = $derived(route.url.pathname.split('/')[2] || 'ai');

  async function loadAiStatus() {
    try {
      aiStatus = await api<AiStatus>('/ai/keys');
      selectedKey = aiStatus.active_id || '';
      selectedProvider = activeCredential?.provider || aiStatus.keys[0]?.provider || 'openai';
      selectedModel = aiStatus.model;
    } catch { aiError = 'Could not load AI credentials.'; }
  }

  onMount(() => {
    zone = Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
    void loadAiStatus();
    void api<{ week_start: WeekStart; weight_unit: string }>('/preferences').then((saved) => {
      weekStart = saved.week_start; weightUnit = saved.weight_unit;
    }).catch(() => preferenceError = 'Could not load preferences');
  });

  async function saveAiKey(event: SubmitEvent) {
    event.preventDefault();
    aiBusy = true; aiError = ''; aiMessage = '';
    try {
      await api<AiStatus>('/ai/keys', { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ provider: aiProvider, key: aiKey, expires_on: aiExpiry || null }) });
      aiKey = ''; aiExpiry = '';
      await loadAiStatus();
      aiMessage = aiStatus.persistent ? 'Credential saved in the encrypted vault.' : 'Credential saved until the server restarts.';
    } catch { aiError = 'Could not save credential. Check the expiry date.'; }
    finally { aiBusy = false; }
  }

  function chooseProvider(provider: Provider) {
    selectedProvider = provider;
    selectedKey = aiStatus.keys.find((key) => key.provider === provider)?.id || '';
    selectedModel = defaultModels[provider];
  }

  function chooseKey(id: string) {
    selectedKey = id;
    if (id === aiStatus.active_id) selectedModel = aiStatus.model;
  }

  async function saveSelection() {
    if (!selectedKey) { aiError = 'Add a credential for this provider first.'; return; }
    if (selectedProvider !== 'openrouter' && selectedModel.includes('/')) {
      aiError = 'Models such as google/gemini-3.1-flash-lite are OpenRouter IDs. Select an OpenRouter credential and token.';
      return;
    }
    aiBusy = true; aiError = ''; aiMessage = '';
    try {
      await api<AiStatus>('/ai/selection', { method: 'PUT', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ id: selectedKey, model: selectedModel }) });
      await loadAiStatus();
      aiMessage = 'Active provider, token and model updated.';
    } catch { aiError = 'Could not activate this credential. It may have expired.'; }
    finally { aiBusy = false; }
  }

  async function removeAiKey(id: string) {
    if (!confirm('Remove this AI credential?')) return;
    aiBusy = true; aiError = ''; aiMessage = '';
    try {
      await api<void>(`/ai/keys/${id}`, { method: 'DELETE' });
      await loadAiStatus();
      aiMessage = 'Credential removed.';
    } catch { aiError = 'Could not remove credential.'; }
    finally { aiBusy = false; }
  }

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

  function chooseBackup(file: File | null) {
    backupFile = file; backupData = null; restorePreview = null; choices = {}; defaultChoice = '';
  }

  async function checkBackup() {
    if (!backupFile) return;
    busy = true; error = ''; message = ''; restorePreview = null; choices = {}; defaultChoice = '';
    try {
      backupData = JSON.parse(await backupFile.text());
      const response = await fetch('/api/v1/data/restore/preview', {
        method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ backup: backupData })
      });
      if (!response.ok) throw new Error(await response.text() || `Check failed (${response.status})`);
      restorePreview = await response.json() as RestoreReport;
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not read backup'; }
    finally { busy = false; }
  }

  // Every conflict needs a decision: a bulk choice, or one per conflict when all are listed.
  const undecided = $derived(!restorePreview ? 0 : defaultChoice ? 0
    : restorePreview.conflict_total - restorePreview.conflicts.filter((c) => choices[c.id]).length);

  function setAll(choice: Choice) {
    defaultChoice = choice;
    choices = {};
  }

  async function restoreData() {
    if (!backupData || !restorePreview || undecided > 0 || busy) return;
    if (prompt('Restore merges the backup into your data using the decisions above. Type RESTORE to continue:') !== 'RESTORE') return;
    busy = true; error = ''; message = '';
    try {
      const response = await fetch('/api/v1/data/restore', {
        method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ backup: backupData, confirmation: 'RESTORE',
          resolutions: { default: defaultChoice || undefined, choices } })
      });
      if (!response.ok) throw new Error(await response.text() || `Restore failed (${response.status})`);
      const restored = await response.json() as { rows: number; report: RestoreReport };
      message = `Restored ${restored.rows} records; skipped ${Object.values(restored.report.tables).reduce((n, t) => n + t.identical, 0)} identical rows. Reference foods were not changed.`;
      restorePreview = null; backupData = null;
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Restore failed'; }
    finally { busy = false; }
  }

  const show = (value: unknown) => value === null || value === undefined ? '—' : String(value);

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
  <AppHeader title="Settings" />
  <SettingsTabs current={section} />
  <section class="card" aria-label="Week preferences">
    <h2>Diary & program week</h2>
    <label>First day of week <select bind:value={weekStart}>
      <option value="monday">Monday</option><option value="sunday">Sunday</option>
    </select></label>
    <p>Also sets the program check-in day. Existing check-ins remain in history.</p>
    <button onclick={saveWeekStart}>Save week preference</button>
    {#if preferenceError}<p role="alert" class="error">{preferenceError}</p>{/if}
  </section>
  {#if section === 'ai'}
  <section class="card" aria-label="AI credentials">
    <h2>AI describe credentials</h2>
    <p>{aiStatus.persistent ? 'Credentials and selection are saved in an encrypted vault and survive restarts.' : 'Website-added credentials are held in memory only and forgotten on restart. Tokens injected at startup by Proton Pass CLI are reloaded on each restart. Configure a server-side vault key to persist website-added credentials.'} Keys are never included in backups or returned by the server. Anyone with access to this server can manage them.</p>
    {#if aiError}<p class="error" role="alert">{aiError}</p>{/if}
    {#if aiMessage}<p role="status">{aiMessage}</p>{/if}
    <form onsubmit={saveAiKey} autocomplete="off">
      <label>Provider <select bind:value={aiProvider}>
        <option value="openai">OpenAI</option><option value="openrouter">OpenRouter</option>
        <option value="anthropic">Anthropic</option><option value="gemini">Google Gemini</option>
      </select></label>
      <label>API token <input type="password" name="ai-key" autocomplete="off" required bind:value={aiKey} /></label>
      <label>Expiry date (optional, UTC) <input type="date" bind:value={aiExpiry} /></label>
      <button class="action" type="submit" disabled={aiBusy || !aiKey.trim()}>Add credential</button>
    </form>
    <h3>Active AI configuration</h3>
    <p>Currently using: {activeCredential ? `${activeCredential.provider} · ${aiStatus.model}` : 'None'}</p>
    <label>Provider to use <select value={selectedProvider} onchange={(event) => chooseProvider(event.currentTarget.value as Provider)}>
      <option value="openai">OpenAI</option><option value="openrouter">OpenRouter</option>
      <option value="anthropic">Anthropic</option><option value="gemini">Google Gemini</option>
    </select></label>
    <label>Token to use <select value={selectedKey} onchange={(event) => chooseKey(event.currentTarget.value)} disabled={!credentialsForProvider.length}>
      {#if !credentialsForProvider.length}<option value="">No tokens for this provider</option>{/if}
      {#each credentialsForProvider as key (key.id)}
        <option value={key.id}>Created {new Date(key.created_at).toLocaleString()}{key.expires_on ? ` · expires ${key.expires_on}` : ''}</option>
      {/each}
    </select></label>
    <label>Model to use <input bind:value={selectedModel} required maxlength="120" /></label>
    <button class="action" disabled={aiBusy || !selectedKey || !selectedModel.trim()} onclick={saveSelection}>Activate provider, token and model</button>
    <p>OpenRouter model IDs (for example <code>google/gemini-3.1-flash-lite</code>) need an OpenRouter token, not an OpenAI token.</p>
    <h3>Saved credentials</h3>
    {#if aiStatus.keys.length}
      <div class="table-scroll"><table>
        <thead><tr><th>Provider</th><th>Created</th><th>Last used</th><th>Expires</th><th></th></tr></thead>
        <tbody>{#each aiStatus.keys as key (key.id)}
          <tr>
            <td>{key.provider}{aiStatus.active_id === key.id ? ' (active)' : ''}</td>
            <td>{new Date(key.created_at).toLocaleString()}</td>
            <td>{key.last_used ? new Date(key.last_used).toLocaleString() : 'Never'}</td>
            <td>{key.expires_on || '—'}</td>
            <td><button class="quiet" disabled={aiBusy} onclick={() => removeAiKey(key.id)}>Remove</button></td>
          </tr>
        {/each}</tbody>
      </table></div>
    {:else}<p>No credentials added yet.</p>{/if}
  </section>
  {:else}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  {/if}
  {#if section === 'export'}
  <section class="card">
    <h2>Export history</h2>
    <p>Download your user-owned data. JSON is restorable here; the CSV ZIP contains one table per file for spreadsheet use. Reference food catalogues are not included.</p>
    <a class="action" href="/api/v1/data/export" download="fitness-tracker-backup.json">Download JSON backup</a>
    <a class="action" href="/api/v1/data/export/csv" download="fitness-tracker-csv-backup.zip">Download CSV tables (ZIP)</a>
  </section>
  {/if}
  {#if section === 'restore'}
  <section class="card">
    <h2>Restore JSON backup</h2>
    <p>Restore merges a backup into your existing data. Identical rows are skipped, new rows are added, and rows that differ are shown below so you can choose which version to keep before anything is written. Import the reference food catalogues first if the backup uses them.</p>
    <label>Backup (.json) <input type="file" accept=".json,application/json" onchange={(e) => chooseBackup(e.currentTarget.files?.[0] ?? null)} /></label>
    <button class="action" disabled={busy || !backupFile} onclick={checkBackup}>{busy && !restorePreview ? 'Checking…' : 'Check backup'}</button>
  </section>
  {#if restorePreview}
    <section class="card" aria-label="Restore review">
      <h2>Review restore</h2>
      <div class="table-scroll"><table>
        <thead><tr><th>Table</th><th>New</th><th>Identical (skipped)</th><th>Conflicts</th></tr></thead>
        <tbody>
          {#each Object.entries(restorePreview.tables).filter(([, t]) => t.new + t.identical + t.kept + t.replaced + t.skipped > 0) as [name, t]}
            <tr><td>{name}</td><td>{t.new}</td><td>{t.identical}</td><td>{t.kept + t.replaced}</td></tr>
          {/each}
        </tbody>
      </table></div>
      {#if restorePreview.conflict_total === 0}
        <p>No conflicts. New rows, if any, can be restored without replacing existing data.</p>
      {:else}
        <h3>{restorePreview.conflict_total} conflicts</h3>
        <p>These rows exist in both places with different values. <strong>Keep existing</strong> leaves your current data alone; <strong>Use backup</strong> overwrites it. Rows that belong to someone else can only be kept.</p>
        <p>
          <button class="quiet" class:selected={defaultChoice === 'keep'} onclick={() => setAll('keep')}>Keep existing for all</button>
          <button class="quiet" class:selected={defaultChoice === 'replace'} onclick={() => setAll('replace')}>Use backup for all</button>
          {#if defaultChoice}<button class="quiet" onclick={() => { defaultChoice = ''; }}>Decide individually</button>{/if}
        </p>
        {#if restorePreview.conflicts.length < restorePreview.conflict_total}
          <p>Showing the first {restorePreview.conflicts.length} of {restorePreview.conflict_total}. Choose a bulk option above to cover all of them.</p>
        {/if}
        <div class="table-scroll"><table>
          <thead><tr><th>Record</th><th>Field</th><th>Existing</th><th>Backup</th><th>Decision</th></tr></thead>
          <tbody>
            {#each restorePreview.conflicts as conflict (conflict.id)}
              {#each conflict.differing.length ? conflict.differing : ['id (already in use)'] as field, i}
                <tr>
                  {#if i === 0}<td rowspan={Math.max(1, conflict.differing.length)}>{conflict.label}</td>{/if}
                  <td>{field}</td>
                  <td>{show(conflict.existing[field])}</td>
                  <td>{show(conflict.incoming[field])}</td>
                  {#if i === 0}
                    <td rowspan={Math.max(1, conflict.differing.length)}>
                      <select aria-label={`Decision for ${conflict.label}`} disabled={!!defaultChoice}
                        value={(defaultChoice === 'replace' && !conflict.replaceable ? 'keep' : defaultChoice) || choices[conflict.id] || ''}
                        onchange={(e) => { const v = e.currentTarget.value as Choice | ''; if (v) choices[conflict.id] = v; else delete choices[conflict.id]; }}>
                        <option value="">Choose…</option>
                        <option value="keep">Keep existing</option>
                        {#if conflict.replaceable}<option value="replace">Use backup</option>{/if}
                      </select>
                    </td>
                  {/if}
                </tr>
              {/each}
            {/each}
          </tbody>
        </table></div>
      {/if}
      {#if undecided > 0}<p role="status">{undecided} conflicts still need a decision.</p>{/if}
      <button class="action" disabled={busy || undecided > 0} onclick={restoreData}>Restore…</button>
      <button class="quiet" disabled={busy} onclick={() => { restorePreview = null; backupData = null; }}>Cancel</button>
    </section>
  {/if}
  {/if}
  {#if section === 'import'}
  <form class="card import-form" onsubmit={inspect}>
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
      {#if preview.library.length}
        <h3>Recipes & custom foods ({preview.library.length})</h3>
        <p>Enter missing masses and quantities or remove incomplete rows before confirming. Custom-food nutrients refer to the exported serving weight; recipe nutrients refer to the whole recipe. Recipes retain original instructions and ingredient text, with an explicit nutrient-snapshot ingredient (the export has no food IDs).</p>
        <button onclick={() => { if (preview) preview.library = []; }}>Skip library import</button>
        {#each preview.library as food, i}
          <div class="card">
            <label>Name <input bind:value={food.name} /></label>
            <small>{food.recipe ? 'Recipe' : 'Custom food'} · {food.nutrients.energy ?? '—'} kcal exported</small>
            <label>{food.recipe ? 'Total cooked weight (g)' : 'Exported serving weight (g)'} <input type="number" min="0.01" step="any" bind:value={food.grams} /></label>
            <label>{food.recipe ? 'Number of servings' : 'Exported serving quantity'} <input type="number" min="0.01" step="any" bind:value={food.servings} /></label>
            {#if food.notes}<details><summary>Ingredients & instructions</summary><pre style="white-space: pre-wrap">{food.notes}</pre></details>{/if}
            <button onclick={() => { if (preview) preview.library = preview.library.filter((_, index) => index !== i); }}>Remove {food.name}</button>
          </div>
        {/each}
      {/if}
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
      <p>{result.library_foods} recipes/custom foods added (existing imports preserved).</p>
      <p>{result.entries} food entries, {result.foods} foods, {result.weigh_ins} weigh-ins and {result.targets} historical targets processed. {result.skipped} food rows skipped.</p>
      <p>Profile {result.profile ? 'added' : 'unchanged'} · Goal {result.goal ? 'added' : 'unchanged'} · {result.incomplete_days} incomplete-day flags processed.</p>
      <p><a href="/diary">View diary</a> · <a href="/weight">View weight history</a></p>
    </section>
  {/if}
  {/if}
  {#if section === 'reset'}
  <section class="card">
    <h2>Reset data</h2>
    <p>Reset permanently removes your user data, including imported history, custom foods, recipes, goals and diary. CNF, USDA and Open Food Facts reference foods remain.</p>
    <button class="quiet" disabled={busy} onclick={resetData}>Reset my data…</button>
  </section>
  {/if}
</main>

<style>
  .import-form label { display: block; margin: 1rem 0; }
  .import-form input[type='file'], .import-form input[type='text'] {
    display: block;
    width: 100%;
    min-width: 0;
    max-width: 100%;
    margin-top: .4rem;
    font: inherit;
  }
  .import-form input[type='file'] { overflow: hidden; }
  .import-form input[type='text'] { padding: .7rem; border: 1px solid #b7c9b7; border-radius: .5rem; }
  .table-scroll { overflow-x: auto; max-height: 28rem; overflow-y: auto; }
  table { border-collapse: collapse; width: 100%; }
  td, th { padding: .3rem; border-bottom: 1px solid #aaa5; text-align: left; }
  td input { min-width: 5rem; max-width: 11rem; }
  .selected { font-weight: 700; text-decoration: underline; }
</style>
