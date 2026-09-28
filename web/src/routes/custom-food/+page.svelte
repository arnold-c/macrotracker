<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { api, localDay } from '$lib/api';
  import { labelToPer100 } from '$lib/label';

  interface Definition { key: string; name: string; unit: string }
  const common = new Set(['energy', 'fat', 'saturated_fat', 'trans_fat', 'carbohydrate',
    'fibre', 'sugars', 'protein', 'cholesterol', 'sodium', 'potassium', 'calcium', 'iron']);
  let definitions = $state<Definition[]>([]);
  let date = $state('');
  let barcode = $state('');
  let name = $state('');
  let brand = $state('');
  let servingName = $state('1 serving');
  let grams = $state<number | undefined>();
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
          const serving = food.portions.find((p) => p.is_label_serving)
            || food.portions.find((p) => p.name !== '1 g' && p.name !== '100 g');
          grams = serving?.grams ?? 100;
          servingName = serving?.name ?? '100 g';
          values = Object.fromEntries(food.nutrients.map((n) =>
            [n.key, String(Number((n.amount_per_100g * grams! / 100).toFixed(6)))]));
        }).catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load original food'; });
    }
    api<Definition[]>('/nutrients').then((found) => { definitions = found; })
      .catch((cause) => { error = cause instanceof Error ? cause.message : 'Could not load nutrient fields'; });
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (grams === undefined) return;
    busy = true;
    error = '';
    try {
      const nutrients = labelToPer100(values, grams);
      const created = await api<{ id: string }>('/custom-foods', {
        method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ name: name.trim(), brand: brand.trim() || null,
          nutrients, portions: [{ name: servingName.trim(), grams, is_label_serving: true }],
          barcodes: barcode ? [barcode] : [] })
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
      <label>Serving name <input required bind:value={servingName} /></label>
      <label>Serving weight (g) <input type="number" min="0.01" step="any" required bind:value={grams} /></label>
      <p>Serving weight must be a mass in grams, not a volume in mL. Use 100 g to enter values already per 100 g.</p>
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
