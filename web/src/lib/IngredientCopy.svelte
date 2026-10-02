<script lang="ts">
  import EditDeleteAction from './EditDeleteAction.svelte';
  import { api, ApiError } from './api';
  import { buildPortions, type MeasureInput } from './custom-portions';
  import type { NutrientPer100g } from './nutrition';
  import type { Portion } from './portions';
  import {
    copyPortions,
    describedSelection,
    volumeUnit,
    type CopySelection,
    type PortionReference as Reference,
  } from './serving-lookup';
  import PortionReference from './PortionReference.svelte';
  import AiTrace from './AiTrace.svelte';
  import type { AiTrace as RequestTrace } from './ai-diagnostics';

  let {
    foodId,
    foodName,
    requestedMeasure,
    existingReference,
    existingPortions = [],
    onCreated,
  }: {
    foodId: string;
    foodName: string;
    requestedMeasure?: MeasureInput;
    existingReference?: Reference | null;
    existingPortions?: Portion[];
    onCreated: (
      food: {
        id: string;
        name: string;
        brand: string | null;
        portions: Portion[];
        portion_reference: Reference | null;
      },
      selection?: CopySelection,
    ) => void | Promise<void>;
  } = $props();
  let open = $state(false);
  let name = $state('');
  let quantity = $state(1);
  let label = $state('tsp');
  let grams = $state(0);
  let busy = $state(false);
  let error = $state('');
  let notice = $state('');
  let reference = $state<Reference | null>(null);
  let trace = $state<RequestTrace | null>(null);
  let createdId = $state('');

  function start() {
    name = foodName;
    const measure = requestedMeasure ??
      existingReference ?? { quantity: 1, label: 'tsp' };
    quantity = measure.quantity;
    label = volumeUnit(measure.label) ?? measure.label;
    if (existingReference) {
      const selected = describedSelection(existingPortions, {
        quantity,
        label,
      });
      grams = selected
        ? existingPortions.find((p) => p.id === selected.portionId)!.grams *
          selected.quantity
        : existingReference.grams;
    }
    open = true;
  }

  async function create(selectMeasure: boolean) {
    if (!name.trim()) throw new Error('Enter a name for your copy.');
    const added = buildPortions({ quantity: Number(quantity), label }, [
      { quantity: Number(grams), label: 'g' },
    ]);
    if (!createdId || existingReference) {
      const source = await api<{
        brand: string | null;
        barcodes: string[];
        nutrients: NutrientPer100g[];
        portions: Portion[];
      }>(`/foods/${encodeURIComponent(foodId)}`);
      const payload = {
        name: name.trim(),
        brand: source.brand,
        nutrients: Object.fromEntries(
          source.nutrients.map((n) => [n.key, n.amount_per_100g]),
        ),
        portions: copyPortions(added, source.portions),
        portion_reference: reference,
      };
      if (existingReference) {
        await api<void>(`/custom-foods/${encodeURIComponent(foodId)}`, {
          method: 'PUT',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({
            ...payload,
            barcodes: source.barcodes,
            revise_history: false,
          }),
        });
        createdId = foodId;
      } else {
        const created = await api<{ id: string }>('/custom-foods', {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ ...payload, barcodes: [] }),
        });
        createdId = created.id;
      }
    }
    // Retain the ID if loading/selecting fails: retry must not create duplicates.
    const detail = await api<{
      name: string;
      brand: string | null;
      portions: Portion[];
      portion_reference: Reference | null;
    }>(`/foods/${encodeURIComponent(createdId)}`);
    const selection = selectMeasure
      ? (describedSelection(detail.portions, {
          quantity: Number(quantity),
          label,
        }) ?? undefined)
      : undefined;
    await onCreated({ id: createdId, ...detail }, selection);
    open = false;
  }

  async function save() {
    busy = true;
    error = '';
    try {
      await create(!!reference || !!existingReference);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not create copy';
    } finally {
      busy = false;
    }
  }

  async function lookup() {
    busy = true;
    error = '';
    notice = '';
    trace = null;
    reference = null;
    try {
      const unit = volumeUnit(label);
      if (!unit)
        throw new Error(
          'Web lookup supports tsp, tbsp, cup and mL. Other measures can be entered manually.',
        );
      label = unit;
      const result = await api<{
        reference: Reference | null;
        trace: RequestTrace;
      }>('/foods/serving-lookup', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          food_id: foodId,
          quantity: Number(quantity),
          label,
        }),
      });
      trace = result.trace;
      reference = result.reference;
      if (!reference) {
        notice =
          'No reliable equivalence found. No copy was created. Enter a measured weight manually.';
        return;
      }
      grams = reference.grams;
      await create(true);
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Could not research serving size';
      if (cause instanceof ApiError)
        trace =
          (cause.details as { trace?: RequestTrace } | undefined)?.trace ??
          null;
    } finally {
      busy = false;
    }
  }
</script>

{#if !open}
  {#if existingReference}
    <EditDeleteAction
      kind="edit"
      label="Adjust serving conversion"
      onclick={start}
    />
  {:else}
    <button class="quiet" type="button" onclick={start}
      >Create custom copy / add measure</button
    >
  {/if}
{:else}
  <section class="card">
    <p>
      {existingReference
        ? 'Adjust this custom food’s conversion without changing its nutrition per 100 g or historical diary snapshots. The original researched reference stays unchanged.'
        : 'Create your own food with the same nutrition. The original catalogue entry stays unchanged; this recipe will use your copy.'}
    </p>
    <label
      >Copy name<input
        bind:value={name}
        disabled={busy || (!!createdId && !existingReference)}
      /></label
    >
    <label
      >Measure amount<input
        type="number"
        min="0.001"
        step="any"
        bind:value={quantity}
        disabled={busy || (!!createdId && !existingReference)}
      /></label
    >
    <label
      >Unit or label<input
        bind:value={label}
        placeholder="tsp, tbsp, cup, piece…"
        disabled={busy || (!!createdId && !existingReference)}
      /></label
    >
    <label
      >Equivalent weight (g)<input
        type="number"
        min="0.001"
        step="any"
        bind:value={grams}
        disabled={busy || (!!createdId && !existingReference)}
      /></label
    >
    <p>
      Volume conversions use a metric cup (250 mL), tablespoon (15 mL), and
      teaspoon (5 mL). You can edit further measures in Library.
    </p>
    {#if !existingReference}
      <p>
        <small
          >Web lookup uses the separate Serving-size lookup model in Settings →
          AI (OpenRouter). Clicking below authorizes a paid search and creates
          the copy if a verified source is found. The entered measure will be
          selected, rather than preserving a fallback gram amount.</small
        >
      </p>
      <button
        type="button"
        disabled={busy ||
          !!createdId ||
          !volumeUnit(label) ||
          !Number.isFinite(Number(quantity)) ||
          Number(quantity) <= 0}
        onclick={lookup}
        >{busy ? 'Working…' : 'Find equivalent and create copy'}</button
      >
    {/if}
    {#if notice}<p role="status">{notice}</p>{/if}
    {#if reference}<PortionReference {reference} />{/if}
    {#if trace}<AiTrace {trace} label="Serving-size lookup" />{/if}
    {#if error}<p role="alert">{error}</p>{/if}
    <button type="button" disabled={busy} onclick={save}
      >{existingReference
        ? 'Update conversion and use in recipe'
        : createdId
          ? 'Retry using saved copy'
          : 'Save copy and use in recipe'}</button
    >
    <button
      class="quiet"
      type="button"
      disabled={busy}
      onclick={() => (open = false)}>Cancel</button
    >
  </section>
{/if}
