<script lang="ts">
  import AppHeader from '$lib/AppHeader.svelte';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { api, localDay } from '$lib/api';
  import { forPortion } from '$lib/nutrition';
  import { preferredBarcodeMatch } from '$lib/barcode';
  import PortionPicker from '$lib/PortionPicker.svelte';
  import FoodSearch from '$lib/FoodSearch.svelte';
  import LastUsed from '$lib/LastUsed.svelte';
  import type { Food, Results } from '$lib/food-search';
  import { initialPortion } from '$lib/portions';
  import { withReplacement } from '$lib/food-replacement';
  let replaceId = $state('');

  interface Portion { id: string; name: string; grams: number; is_label_serving: boolean }
  interface Detail {
    portions: Portion[];
    default_portion_id: string;
    default_quantity: number;
    nutrients: { key: string; amount_per_100g: number }[];
  }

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
  let scannedBarcode = $state('');

  onMount(() => {
    const params = new URLSearchParams(window.location.search);
    date = params.get('date') || localDay(new Date());
    replaceId = params.get('replace') || '';
    const barcode = params.get('barcode');
    const saved = params.get('selected');
    if (saved) void choose({ id: saved, name: params.get('name') || 'Custom food', brand: null, source: 'custom' });
    else if (barcode) void lookupBarcode(barcode);
    const now = new Date();
    time = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
  });

  async function lookupBarcode(code: string) {
    scannedBarcode = code;
    error = '';
    try {
      const matches = await api<Food[]>(`/foods/barcode/${encodeURIComponent(code)}`);
      const preferred = preferredBarcodeMatch(matches);
      if (preferred) await choose(preferred);
      else if (!matches.length) await goto(withReplacement(`/custom-food?date=${encodeURIComponent(date)}&barcode=${encodeURIComponent(code)}`, replaceId));
      else results = { custom: matches, common: [], branded: [] };
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Barcode lookup failed'; }
  }

  function searchInput() {
    scannedBarcode = '';
    selected = null;
    detail = null;
  }

  async function choose(food: Food) {
    selected = food;
    detail = null;
    error = '';
    try {
      const found = await api<Detail>(`/foods/${food.id}`);
      if (selected?.id === food.id) {
        detail = found;
        const initial = initialPortion(found.portions, found.default_portion_id, found.default_quantity);
        portionId = initial.id;
        quantity = initial.quantity;
      }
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
      await api(replaceId ? `/diary/${encodeURIComponent(replaceId)}` : '/diary', { method: replaceId ? 'PATCH' : 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ food_id: selected.id, portion_id: portion.id, quantity,
          eaten_at: eaten.toISOString(), local_date: date,
          time_zone: Intl.DateTimeFormat().resolvedOptions().timeZone }) });
      await goto(`/diary?date=${date}`);
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not log food'; }
    finally { busy = false; }
  }
</script>

<svelte:head><title>Add food · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title={replaceId ? 'Replace diary food' : 'Add food'} {date} />
  {#if replaceId}<p>The selected food will replace the existing entry in place, preserving its date and time.</p>
    <a href={`/diary?date=${date}`}>Cancel replacement</a>
    <a href={withReplacement(`/scan?date=${date}`, replaceId)}>Barcode scan</a>
    <a href={withReplacement(`/custom-food?date=${date}`, replaceId)}>Label scan</a>
  {/if}
  <FoodSearch bind:query bind:results onSelect={choose} onInput={searchInput} showResults={!selected} barcode={!!scannedBarcode} />
  {#if error}<p class="error" role="alert">{error}</p>
    {#if scannedBarcode && !selected}<p><a href={withReplacement(`/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}`, replaceId)}>Create food or scan its label</a></p>{/if}
  {/if}
  {#if scannedBarcode && results && !selected && !results.custom.length && !results.common.length && !results.branded.length}
    <a class="action" href={withReplacement(`/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}`, replaceId)}>Create food or scan its label for this barcode</a>
  {/if}
  {#if !selected}<p><a href={withReplacement(date ? `/custom-food?date=${date}` : '/custom-food', replaceId)}>Create a custom food</a></p>{/if}
  {#if selected}
    <button class="quiet" onclick={() => { selected = null; detail = null; }}>← Results</button>
    <h2>{selected.name}</h2>
    <LastUsed foodId={selected.id} />
    {#if scannedBarcode}
      <p>Not the right nutrition or serving size? <a href={withReplacement(`/custom-food?date=${date}&barcode=${encodeURIComponent(scannedBarcode)}&from=${encodeURIComponent(selected.id)}&name=${encodeURIComponent(selected.name)}&brand=${encodeURIComponent(selected.brand || '')}`, replaceId)}>Create a corrected food for this barcode</a>. It will be offered first next time you scan.</p>
    {/if}
    {#if detail}
      <form class="card" onsubmit={log}>
        <PortionPicker portions={detail.portions} bind:portionId bind:quantity />
        <h3>Nutrition preview</h3>
        <p>Values from {selected.source === 'custom' ? 'your custom food' : selected.source === 'off' ? 'Open Food Facts' : selected.source.toUpperCase()}. Confirm the label before logging.</p>
        <table class="nutrition"><thead><tr><th>Nutrient</th><th>Per 100 g</th><th>For {display(mass)} g</th></tr></thead>
          <tbody>{#each macros as macro}
            <tr><th>{macro.label}</th><td>{display(detail.nutrients.find((n) => n.key === macro.key)?.amount_per_100g)} {macro.unit}</td>
              <td>{display(forPortion(detail.nutrients, macro.key, mass))} {macro.unit}</td></tr>
          {/each}</tbody>
        </table>
        <details><summary>All reported nutrients</summary><ul>
          {#each detail.nutrients as nutrient}
            <li>{nutrient.key}: {display(nutrient.amount_per_100g)} per 100 g · {display(forPortion(detail.nutrients, nutrient.key, mass))} for {display(mass)} g</li>
          {/each}
        </ul></details>
        {#if !replaceId}<label>Time <input type="time" required bind:value={time} /></label>{/if}
        <button class="action" type="submit" disabled={busy || !portion}>{replaceId ? 'Replace food' : 'Log food'}</button>
      </form>
    {:else}<p>Loading food…</p>{/if}
  {/if}
</main>
