<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { api, localDay } from '$lib/api';
  import { labelToPer100 } from '$lib/label';
  import { buildPortions, parseServingName, type MeasureInput } from '$lib/custom-portions';
  import { isMassOnly } from '$lib/portions';

  interface Definition { key: string; name: string; unit: string }
  const common = new Set(['energy', 'fat', 'saturated_fat', 'trans_fat', 'carbohydrate',
    'fibre', 'sugars', 'protein', 'cholesterol', 'sodium', 'potassium', 'calcium', 'iron']);
  let definitions = $state<Definition[]>([]);
  let date = $state('');
  let barcode = $state('');
  let name = $state('');
  let brand = $state('');
  let measures = $state<MeasureInput[]>([
    { quantity: 1, label: 'serving', weight: 0, weightUnit: 'g' }
  ]);
  const suggestedLabels = ['serving', 'portion', 'tsp', 'tbsp', 'cup', 'mL',
    'can', 'bottle', 'container', 'scoop', 'piece', 'slice', 'bar', 'egg'];
  function updateMeasure(index: number, change: Partial<MeasureInput>) {
    measures = measures.map((measure, position) => position === index ? { ...measure, ...change } : measure);
  }
  let values = $state<Record<string, string>>({});
  let error = $state('');
  let busy = $state(false);

  onMount(() => {
    const params = new URLSearchParams(window.location.search);
    date = params.get('date') || localDay(new Date());
    barcode = params.get('barcode') || '';
    name = params.get('name') || '';
    brand = params.get('brand') || '';
    const from = params.get('from');
    if (from) {
      api<{ portions: { name: string; grams: number; is_label_serving: boolean }[];
        nutrients: { key: string; amount_per_100g: number }[] }>(`/foods/${encodeURIComponent(from)}`)
        .then((food) => {
          const serving = food.portions.find((p) => p.is_label_serving && !isMassOnly(p.name))
            || food.portions.find((p) => !['1 g', '1 oz', '100 g'].includes(p.name) && !isMassOnly(p.name));
          const mass = serving?.grams ?? 100;
          const parsed = parseServingName(serving?.name ?? '1 serving');
          measures = [{ quantity: parsed.quantity, label: parsed.label,
            weight: mass, weightUnit: 'g' }];
          values = Object.fromEntries(food.nutrients.map((n) =>
            [n.key, String(Number((n.amount_per_100g * mass / 100).toFixed(6)))]));
        }).catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load original food'; });
    }
    api<Definition[]>('/nutrients').then((found) => { definitions = found; })
      .catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load nutrient fields'; });
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = '';
    try {
      const portions = buildPortions(measures);
      const nutrients = labelToPer100(values, portions[0].grams);
      const created = await api<{ id: string }>('/custom-foods', {
        method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ name: name.trim(), brand: brand.trim() || null,
          nutrients, portions, barcodes: barcode ? [barcode] : [] })
      });
      await goto(`/foods?date=${date}&selected=${encodeURIComponent(created.id)}&name=${encodeURIComponent(name.trim())}`);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not save food'; }
    finally { busy = false; }
  }
</script>

<svelte:head><title>Create food · Fitness Tracker</title></svelte:head>
<main>
  <header><h1>Create food</h1><a href={date ? `/foods?date=${date}` : '/foods'}>Cancel</a></header>
  <p>Copy amounts from the Nutrition Facts label <strong>per serving</strong>. Leave an unknown nutrient blank; enter 0 only when the label says zero.</p>
  <p>If correcting an existing listing, its values and serving are prefilled as a starting point. Check every field against the product label; changing the serving weight does not automatically rescale the amounts you enter below.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <form onsubmit={save}>
    <section class="card">
      <label>Food name <input required bind:value={name} /></label>
      <label>Brand <input bind:value={brand} /></label>
      <label>Barcode (optional) <input inputmode="numeric" bind:value={barcode} /></label>
      <h2>Serving from the nutrition label</h2>
      <p>Enter the serving quantity and its label separately (for example, 2 + tbsp). Choose a suggestion or type your own label.</p>
      <datalist id="serving-labels">
        {#each suggestedLabels as suggestion}<option value={suggestion}></option>{/each}
      </datalist>
      {#each measures as measure, index (index)}
        <div class="measure-row">
          {#if index > 0}<h3>Equivalent measure {index}</h3>{/if}
          <div class="measure-fields">
            <label>Serving quantity <input type="number" min="0.01" step="any" required value={measure.quantity}
              oninput={(event) => updateMeasure(index, { quantity: Number(event.currentTarget.value) })} /></label>
            <label>Serving label <input list="serving-labels" required value={measure.label}
              oninput={(event) => updateMeasure(index, { label: event.currentTarget.value })} /></label>
            <label>Measured weight <input type="number" min="0.0001" step="any" required value={measure.weight || ''}
              oninput={(event) => updateMeasure(index, { weight: Number(event.currentTarget.value) })} /></label>
            <label>Weight unit <select value={measure.weightUnit}
              onchange={(event) => updateMeasure(index, { weightUnit: event.currentTarget.value as 'g' | 'oz' })}>
              <option value="g">g</option><option value="oz">oz</option>
            </select></label>
          </div>
          <label>Known volume in mL (optional) <input type="number" min="0.0001" step="any"
            value={measure.volumeMl ?? ''}
            oninput={(event) => updateMeasure(index, {
              volumeMl: event.currentTarget.value === '' ? undefined : Number(event.currentTarget.value)
            })} /></label>
          {#if index > 0}<button class="quiet" type="button" onclick={() => measures = measures.filter((_, position) => position !== index)}>Remove measure</button>{/if}
        </div>
      {/each}
      <button class="quiet" type="button" onclick={() => measures = [...measures,
        { quantity: 1, label: '', weight: 0, weightUnit: 'g' }]}>+ Add equivalent measure</button>
      <p>Nutrition Facts values below apply to the first measured serving. A liquid's volume alone is not its weight: supply its measured g/oz weight. A known mL volume enables mL, tsp (5 mL), tbsp (15 mL), and metric cup (250 mL) portions. Standard volume labels provide their mL automatically; other labels can use the optional mL field. Explicit equivalents override calculated portions.</p>
    </section>
    {#if definitions.length}
      <section class="card"><h2>Nutrition Facts · per serving</h2>
        {#each definitions.filter((n) => common.has(n.key)) as nutrient (nutrient.key)}
          <label>{nutrient.name} ({nutrient.unit})
            <input type="number" min="0" step="any" inputmode="decimal" value={values[nutrient.key] ?? ''}
              oninput={(event) => { values = { ...values, [nutrient.key]: event.currentTarget.value }; }} />
          </label>
        {/each}
      </section>
      <details class="card"><summary>More nutrients</summary>
        {#each definitions.filter((n) => !common.has(n.key)) as nutrient (nutrient.key)}
          <label>{nutrient.name} ({nutrient.unit})
            <input type="number" min="0" step="any" inputmode="decimal" value={values[nutrient.key] ?? ''}
              oninput={(event) => { values = { ...values, [nutrient.key]: event.currentTarget.value }; }} />
          </label>
        {/each}
      </details>
    {/if}
    <button class="action" type="submit" disabled={busy || !definitions.length}>Save and log food</button>
  </form>
</main>
