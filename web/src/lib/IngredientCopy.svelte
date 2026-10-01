<script lang="ts">
  import { api } from './api';
  import { buildPortions } from './custom-portions';
  import type { NutrientPer100g } from './nutrition';
  import type { Portion } from './portions';

  let { foodId, foodName, onCreated }: {
    foodId: string; foodName: string;
    onCreated: (food: { id: string; name: string; brand: string | null; portions: Portion[] }) => void;
  } = $props();
  let open = $state(false);
  let name = $state('');
  let quantity = $state(1);
  let label = $state('cup');
  let grams = $state(0);
  let busy = $state(false);
  let error = $state('');

  async function save() {
    busy = true; error = '';
    try {
      if (!name.trim()) throw new Error('Enter a name for your copy.');
      const added = buildPortions({ quantity: Number(quantity), label }, [{ quantity: Number(grams), label: 'g' }]);
      const source = await api<{ brand: string | null; nutrients: NutrientPer100g[]; portions: Portion[] }>(`/foods/${encodeURIComponent(foodId)}`);
      const names = new Set(added.map((portion) => portion.name.toLowerCase()));
      const created = await api<{ id: string }>('/custom-foods', {
        method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ name: name.trim(), brand: source.brand, barcodes: [],
          nutrients: Object.fromEntries(source.nutrients.map((n) => [n.key, n.amount_per_100g])),
          portions: [...added, ...source.portions.filter((p) => !names.has(p.name.toLowerCase()))
            .map((p) => ({ name: p.name, grams: p.grams, is_label_serving: false }))] })
      });
      const detail = await api<{ name: string; brand: string | null; portions: Portion[] }>(`/foods/${encodeURIComponent(created.id)}`);
      onCreated({ id: created.id, ...detail });
      open = false;
    } catch (cause) { error = cause instanceof Error ? cause.message : 'Could not create copy'; }
    finally { busy = false; }
  }
</script>

{#if !open}
  <button class="quiet" type="button" onclick={() => { name = foodName; open = true; }}>Create custom copy / add measure</button>
{:else}
  <section class="card">
    <p>Create your own food with the same nutrition. The original catalogue entry stays unchanged; this recipe will use your copy.</p>
    <label>Copy name<input bind:value={name} disabled={busy} /></label>
    <label>Measure amount<input type="number" min="0.001" step="any" bind:value={quantity} disabled={busy} /></label>
    <label>Unit or label<input bind:value={label} placeholder="cup, tablespoon, piece…" disabled={busy} /></label>
    <label>Equivalent weight (g)<input type="number" min="0.001" step="any" bind:value={grams} disabled={busy} /></label>
    <p>Volume conversions use a metric cup (250 mL), tablespoon (15 mL), and teaspoon (5 mL). You can edit further measures in Library.</p>
    {#if error}<p role="alert">{error}</p>{/if}
    <button type="button" disabled={busy} onclick={save}>Save copy and use in recipe</button>
    <button class="quiet" type="button" disabled={busy} onclick={() => open = false}>Cancel</button>
  </section>
{/if}
