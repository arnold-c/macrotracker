<script lang="ts">
  import { onMount } from 'svelte';
  import { json, deviceTimeZone } from '../api';
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';
  interface FoodRow {
    date: string;
    time: string;
    name: string;
    serving: string;
    quantity: number;
    grams_per_serving: number;
    nutrients: Record<string, number>;
  }
  interface WeightRow {
    date: string;
    kg: number;
  }
  interface LibraryRow {
    name: string;
    recipe: boolean;
    grams: number | null;
    servings: number;
    serving: string;
    notes: string;
    nutrients: Record<string, number>;
  }
  interface Preview {
    zone: string;
    rows: FoodRow[];
    weights: WeightRow[];
    skipped: number;
    workbook_id: string | null;
    library: LibraryRow[];
  }
  interface ImportResult {
    profile: boolean;
    goal: boolean;
    weigh_ins: number;
    incomplete_days: number;
    targets: number;
    entries: number;
    foods: number;
    skipped: number;
    library_foods: number;
  }

  let workbook = $state<File | null>(null);
  let foodLog = $state<File | null>(null);
  let zone = $state('');
  let busy = $state(false);
  let preview = $state<Preview | null>(null);
  let result = $state<ImportResult | null>(null);
  let error = $state('');
  let message = $state('');
  let page = $state(0);
  const pageSize = 50;

  onMount(() => { zone = deviceTimeZone() || 'UTC'; });

  async function inspect(event: SubmitEvent) {
    event.preventDefault();
    if (!workbook && !foodLog) return;
    busy = true;
    error = '';
    message = '';
    result = null;
    preview = null;
    const form = new FormData();
    if (workbook) form.append('workbook', workbook);
    if (foodLog) {
      form.append('food_log', foodLog);
      form.append('zone', zone);
    }
    try {
      const response = await fetch('/api/v1/import/macrofactor/preview', {
        method: 'POST',
        body: form,
      });
      if (!response.ok)
        throw new Error(
          (await response.text()) || `Preview failed (${response.status})`,
        );
      preview = (await response.json()) as Preview;
      page = 0;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Preview failed';
    } finally {
      busy = false;
    }
  }

  async function confirmImport() {
    if (!preview) return;
    busy = true;
    error = '';
    try {
      const response = await fetch('/api/v1/import/macrofactor/confirm', {
        method: 'POST',
        ...json(preview),
      });
      if (!response.ok)
        throw new Error(
          (await response.text()) || `Import failed (${response.status})`,
        );
      result = (await response.json()) as ImportResult;
      preview = null;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Import failed';
    } finally {
      busy = false;
    }
  }

</script>

{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if message}<p role="status">{message}</p>{/if}
    <form class="card import-form" onsubmit={inspect}>
      <h2>Import MacroFactor history</h2>
      <p>
        Choose the workbook for weight, profile, goal, targets, recipes and
        custom foods; choose the food-log CSV for diary entries. Files are
        parsed for review first, not imported automatically.
      </p>
      <label
        >MacroFactor workbook (.xlsx) <input
          type="file"
          accept=".xlsx"
          onchange={(e) => {
            workbook = e.currentTarget.files?.[0] ?? null;
            preview = null;
          }}
        /></label
      >
      <label
        >Food log (.csv) <input
          type="file"
          accept=".csv"
          onchange={(e) => {
            foodLog = e.currentTarget.files?.[0] ?? null;
            preview = null;
          }}
        /></label
      >
      <label
        >Time zone used for food log <input
          type="text"
          required={!!foodLog}
          bind:value={zone}
          placeholder="America/Toronto"
        /></label
      >
      <p>
        CSV timestamps have no time zone. Use the zone where you recorded them.
        Limit: 32 MB total.
      </p>
      <button
        class="action"
        type="submit"
        disabled={busy || (!workbook && !foodLog)}
        >{busy ? 'Working…' : 'Preview import'}</button
      >
    </form>
    {#if preview}
      <section class="card" aria-label="Import preview">
        <h2>Review before importing</h2>
        <p>
          {preview.rows.length} food entries, {preview.weights.length} weigh-ins,
          {preview.skipped} invalid food rows skipped. Workbook profile, goal, day
          flags and targets will also be imported if present.
        </p>
        <p>
          Review and edit the table below. Remove any rows you do not want to
          import. Changes are only saved when you press Confirm import.
        </p>
        {#if preview.library.length}
          <h3>Recipes & custom foods ({preview.library.length})</h3>
          <p>
            Confirm the batch once; no per-recipe confirmation is needed.
            Missing masses, invalid rows and uncertain ingredient matches go to
            Library staging for later correction. Recipes are reconstructed
            asynchronously with Describe AI and its configured fallback.
            Exported nutrition remains authoritative until you explicitly switch
            to ingredient-calculated nutrition. Re-import repairs uniquely named
            legacy imports; completed library edits are preserved.
          </p>
          <button
            onclick={() => {
              if (preview) preview.library = [];
            }}>Skip library import</button
          >
          {#each preview.library as food, i}
            <div class="card">
              <label>Name <input bind:value={food.name} /></label>
              <small
                >{food.recipe ? 'Recipe' : 'Custom food'} · {food.nutrients
                  .energy ?? '—'} kcal exported</small
              >
              <label
                >{food.recipe
                  ? 'Total cooked weight (g)'
                  : 'Exported serving weight (g)'}
                <input
                  type="number"
                  min="0.01"
                  step="any"
                  bind:value={food.grams}
                /></label
              >
              <label
                >{food.recipe
                  ? 'Number of servings'
                  : 'Exported serving quantity'}
                <input
                  type="number"
                  min="0.01"
                  step="any"
                  bind:value={food.servings}
                /></label
              >
              {#if food.notes}<details>
                  <summary>Ingredients</summary>
                  <pre style="white-space: pre-wrap">{food.notes}</pre>
                </details>{/if}
              <EditDeleteAction
                kind="delete"
                ariaLabel={`Remove ${food.name} from import`}
                onclick={() => {
                  if (preview)
                    preview.library = preview.library.filter(
                      (_, index) => index !== i,
                    );
                }}
              />
            </div>
          {/each}
        {/if}
        {#if preview.weights.length}
          <h3>Weigh-ins</h3>
          <div class="table-scroll">
            <table>
              <thead><tr><th>Date</th><th>kg</th><th></th></tr></thead><tbody>
                {#each preview.weights as weight, i}<tr>
                    <td
                      ><input
                        aria-label={`Weight date ${i + 1}`}
                        type="date"
                        bind:value={weight.date}
                      /></td
                    >
                    <td
                      ><input
                        aria-label={`Weight kg ${i + 1}`}
                        type="number"
                        min="0.01"
                        step="any"
                        bind:value={weight.kg}
                      /></td
                    >
                    <td
                      ><EditDeleteAction
                        kind="delete"
                        ariaLabel={`Remove imported weigh-in ${i + 1}`}
                        onclick={() => {
                          preview!.weights.splice(i, 1);
                        }}
                      /></td
                    >
                  </tr>{/each}
              </tbody>
            </table>
          </div>
        {/if}
        {#if preview.rows.length}
          <h3>Food entries</h3>
          <p>
            Rows {page * pageSize + 1}–{Math.min(
              (page + 1) * pageSize,
              preview.rows.length,
            )} of {preview.rows.length}
          </p>
          <div class="table-scroll">
            <table>
              <thead
                ><tr
                  ><th>Date</th><th>Time</th><th>Food</th><th>Serving</th><th
                    >Qty</th
                  ><th>g / serving</th><th>kcal</th><th></th></tr
                ></thead
              ><tbody>
                {#each preview.rows.slice(page * pageSize, (page + 1) * pageSize) as row, offset}
                  {@const i = page * pageSize + offset}
                  <tr>
                    <td
                      ><input
                        aria-label={`Food date ${i + 1}`}
                        type="date"
                        bind:value={row.date}
                      /></td
                    >
                    <td
                      ><input
                        aria-label={`Food time ${i + 1}`}
                        type="time"
                        bind:value={row.time}
                      /></td
                    >
                    <td
                      ><input
                        aria-label={`Food name ${i + 1}`}
                        bind:value={row.name}
                      /></td
                    >
                    <td
                      ><input
                        aria-label={`Serving ${i + 1}`}
                        bind:value={row.serving}
                      /></td
                    >
                    <td
                      ><input
                        aria-label={`Quantity ${i + 1}`}
                        type="number"
                        min="0.01"
                        step="any"
                        bind:value={row.quantity}
                      /></td
                    >
                    <td
                      ><input
                        aria-label={`Grams per serving ${i + 1}`}
                        type="number"
                        min="0.01"
                        step="any"
                        bind:value={row.grams_per_serving}
                      /></td
                    >
                    <td
                      ><input
                        aria-label={`Calories ${i + 1}`}
                        type="number"
                        min="0"
                        step="any"
                        bind:value={row.nutrients['Calories (kcal)']}
                      /></td
                    >
                    <td
                      ><EditDeleteAction
                        kind="delete"
                        ariaLabel={`Remove import row ${i + 1}`}
                        onclick={() => {
                          preview!.rows.splice(i, 1);
                          if (page * pageSize >= preview!.rows.length)
                            page = Math.max(0, page - 1);
                        }}
                      /></td
                    >
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          <nav aria-label="Preview pages">
            <button disabled={page === 0} onclick={() => page--}
              >Previous</button
            >
            <button
              disabled={(page + 1) * pageSize >= preview.rows.length}
              onclick={() => page++}>Next</button
            >
          </nav>
          <p>
            Other nutrient totals are preserved from the CSV. Review detailed
            nutrients in your export before confirming.
          </p>
        {/if}
        <button class="action" disabled={busy} onclick={confirmImport}
          >Confirm import</button
        >
        <button class="quiet" disabled={busy} onclick={() => (preview = null)}
          >Cancel</button
        >
      </section>
    {/if}
    {#if result}
      <section class="card" role="status">
        <h2>Import finished</h2>
        <p>
          {result.library_foods} recipes/custom foods added or repaired (completed
          imports preserved). Recipe ingredient reconstruction continues in the background;
          check Library for progress and items needing attention.
        </p>
        <p>
          {result.entries} food entries, {result.foods} foods, {result.weigh_ins}
          weigh-ins and {result.targets} historical targets processed. {result.skipped}
          food rows skipped.
        </p>
        <p>
          Profile {result.profile ? 'added' : 'unchanged'} · Goal {result.goal
            ? 'added'
            : 'unchanged'} · {result.incomplete_days} incomplete-day flags processed.
        </p>
        <p>
          <a href="/library">View Library / import staging</a> ·
          <a href="/diary">View diary</a>
          · <a href="/weight">View weight history</a>
        </p>
      </section>
    {/if}

<style>
  .import-form label {
    display: block;
    margin: 1rem 0;
  }
  .import-form input[type='file'],
  .import-form input[type='text'] {
    display: block;
    width: 100%;
    min-width: 0;
    max-width: 100%;
    margin-top: 0.4rem;
    font: inherit;
  }
  .import-form input[type='file'] {
    overflow: hidden;
  }
  .import-form input[type='text'] {
    padding: 0.7rem;
    border: 1px solid var(--hairline-strong);
    border-radius: 0;
  }
  .table-scroll {
    overflow-x: auto;
    max-height: 28rem;
    overflow-y: auto;
  }
  table {
    border-collapse: collapse;
    width: 100%;
  }
  td,
  th {
    padding: 0.3rem;
    border-bottom: 1px solid #aaa5;
    text-align: left;
  }
  td input {
    min-width: 5rem;
    max-width: 11rem;
  }
</style>

