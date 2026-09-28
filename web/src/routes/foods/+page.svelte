<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { api, amount, localDay, type Nutrient } from '$lib/api';
  import { preferredBarcodeMatch } from '$lib/barcode';

  interface Food { id: string; name: string; brand: string | null; source: string }
  interface Portion { id: string; name: string; grams: number; is_label_serving: boolean }
  interface Detail {
    portions: Portion[];
    default_portion_id: string;
    nutrients: { key: string; amount_per_100g: number }[];
  }
  interface Results { custom: Food[]; common: Food[]; branded: Food[] }

  let date = $state('');
  let query = $state('');
  let results = $state<Results | null>(null);
  let selected = $state<Food | null>(null);
  let detail = $state<Detail | null>(null);
  let portionId = $state('');
  let quantity = $state(1);
  let time = $state('12:00');
  let busy = $state(false);
  let error = $state('');
  let searchRequest = 0;
  let scannedBarcode = $state('');
  let searchTimer: ReturnType<typeof setTimeout>;

  onMount(() => {
    const params = new URLSearchParams(window.location.search);
    date = params.get('date') || localDay(new Date());
    const barcode = params.get('barcode');
    const saved = params.get('selected');
    if (saved) void choose({ id: saved, name: params.get('name') || 'Custom food', brand: null, source: 'custom' });
    else if (barcode) void lookupBarcode(barcode);
    const now = new Date();
    time = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
    return () => { clearTimeout(searchTimer); searchRequest++; };
  });

  async function lookupBarcode(code: string) {
    scannedBarcode = code;
    error = '';
    try {
      const matches = await api<Food[]>(`/foods/barcode/${encodeURIComponent(code)}`);
      const preferred = preferredBarcodeMatch(matches);
      if (preferred) await choose(preferred);
      else results = { custom: matches, common: [], branded: [] };
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Barcode lookup failed'; }
  }

  function search() {
    clearTimeout(searchTimer);
    const current = ++searchRequest;
    results = null;
    scannedBarcode = '';
    selected = null;
    detail = null;
    if (!query.trim()) return;
    searchTimer = setTimeout(async () => {
      try {
        const found = await api<Results>(`/foods/search?q=${encodeURIComponent(query.trim())}`);
        if (current === searchRequest) results = found;
      } catch (cause) { if (current === searchRequest) error = cause instanceof Error ? cause.message : 'Search failed'; }
    }, 250);
  }

  async function choose(food: Food) {
    selected = food;
    detail = null;
    error = '';
    try {
      const found = await api<Detail>(`/foods/${food.id}`);
      if (selected?.id === food.id) { detail = found; portionId = found.default_portion_id; quantity = 1; }
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not load food'; }
  }

  let portion = $derived(detail?.portions.find((item) => item.id === portionId));
  let mass = $derived((portion?.grams || 0) * quantity);
  const macros = [
    { key: 'energy', label: 'Calories', unit: 'kcal' },
    { key: 'protein', label: 'Protein', unit: 'g' },
    { key: 'carbohydrate', label: 'Carbs', unit: 'g' },
    { key: 'fat', label: 'Fat', unit: 'g' },
    { key: 'fibre', label: 'Fibre', unit: 'g' },
    { key: 'sugars', label: 'Sugars', unit: 'g' }
  ];
  function display(value: number | undefined) { return value === undefined ? '—' : Number(value.toFixed(1)).toString(); }
  function useGrams() { quantity = mass || 100; portionId = '1g'; }
  let scaled = $derived((detail?.nutrients || []).map(({ key, amount_per_100g }) => ({
    key, amount: amount_per_100g * (portion?.grams || 0) * quantity / 100
  })) satisfies Nutrient[]);

  async function log(event: SubmitEvent) {
    event.preventDefault();
    if (!selected || !portion || !date || !Number.isFinite(quantity) || quantity <= 0) return;
    const [year, month, day] = date.split('-').map(Number);
    const [hour, minute] = time.split(':').map(Number);
    const eaten = new Date(year, month - 1, day, hour, minute);
    if (localDay(eaten) !== date) { error = 'Choose a valid local time for this day.'; return; }
    busy = true;
    error = '';
    try {
      await api('/diary', { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ food_id: selected.id, portion_id: portion.id, quantity,
          eaten_at: eaten.toISOString(), local_date: date,
          time_zone: Intl.DateTimeFormat().resolvedOptions().timeZone }) });
      await goto(`/?date=${date}`);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not log food'; }
    finally { busy = false; }
  }
</script>

<svelte:head><title>Add food · Fitness Tracker</title></svelte:head>
<main>
  <header><h1>Add food</h1><div class="links"><a href={date ? `/scan?date=${date}` : '/scan'}>Scan barcode</a><a href={date ? `/?date=${date}` : '/'}>Diary</a></div></header>
  <label>Search foods <input type="search" placeholder="Banana, eggs, protein bar…" bind:value={query} oninput={search} /></label>
  {#if error}<p class="error" role="alert">{error}</p>
    {#if scannedBarcode && !selected}<p><a href={`/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}`}>Create food manually</a></p>{/if}
  {/if}
  {#if results && !selected}
    {#each ['custom', 'common', 'branded'] as group}
      {@const foods = results[group as keyof Results]}
      {#if foods.length}
        <section><h2>{group === 'custom' ? (scannedBarcode ? 'Barcode matches' : 'Yours') : group === 'common' ? 'Common foods' : 'Branded foods'}</h2>
          <ul>{#each foods as food (food.id)}
            <li><button class="food-result card" onclick={() => choose(food)}>
              <strong>{food.name}</strong><small>{food.brand || food.source}</small>
            </button></li>
          {/each}</ul>
        </section>
      {/if}
    {/each}
    {#if !results.custom.length && !results.common.length && !results.branded.length}
      <p>{scannedBarcode ? `No food found for ${scannedBarcode}. Try a name search or create it from its label.` : 'No matches. Try a different name.'}</p>
      {#if scannedBarcode}<a class="action" href={`/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}`}>Create food for barcode</a>{/if}
    {/if}
  {/if}
  {#if !selected}<p><a href={date ? `/custom-food?date=${date}` : '/custom-food'}>Create a custom food</a></p>{/if}
  {#if selected}
    <button class="quiet" onclick={() => { selected = null; detail = null; }}>← Results</button>
    <h2>{selected.name}</h2>
    {#if scannedBarcode}
      <p>Not the right nutrition or serving size? <a href={`/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}&from=${encodeURIComponent(selected.id)}&name=${encodeURIComponent(selected.name)}&brand=${encodeURIComponent(selected.brand || '')}`}>Create a corrected food for this barcode</a>. It will be offered first next time you scan.</p>
    {/if}
    {#if detail}
      <form class="card" onsubmit={log}>
        <label>Portion <select bind:value={portionId}>
          {#each detail.portions as option (option.id)}
            <option value={option.id}>{option.name} ({option.grams} g)</option>
          {/each}
        </select></label>
        {#if portionId !== '1g'}<button class="quiet" type="button" onclick={useGrams}>Enter grams directly</button>{/if}
        <label>{portionId === '1g' ? 'Amount (g)' : 'Quantity'} <input type="number" min="0.01" step="any" required bind:value={quantity} /></label>
        <h3>Nutrition preview</h3>
        <p>Values from {selected.source === 'custom' ? 'your custom food' : selected.source === 'off' ? 'Open Food Facts' : selected.source.toUpperCase()}. Confirm the label before logging.</p>
        <table class="nutrition"><thead><tr><th>Nutrient</th><th>Per 100 g</th><th>For {display(mass)} g</th></tr></thead>
          <tbody>{#each macros as macro}
            <tr><th>{macro.label}</th><td>{display(detail.nutrients.find((n) => n.key === macro.key)?.amount_per_100g)} {macro.unit}</td>
              <td>{display(amount(scaled, macro.key))} {macro.unit}</td></tr>
          {/each}</tbody>
        </table>
        <details><summary>All reported nutrients</summary><ul>
          {#each detail.nutrients as nutrient}
            <li>{nutrient.key}: {display(nutrient.amount_per_100g)} per 100 g · {display(amount(scaled, nutrient.key))} for {display(mass)} g</li>
          {/each}
        </ul></details>
        <label>Time <input type="time" required bind:value={time} /></label>
        <button class="action" type="submit" disabled={busy || !portion}>Log food</button>
      </form>
    {:else}<p>Loading food…</p>{/if}
  {/if}
</main>
