<script lang="ts">
  import { loadFoodDetail } from '$lib/foods/food-detail';
  import { json } from '$lib/api';
  import EditDeleteAction from '$lib/ui/EditDeleteAction.svelte';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { withDiaryTime, withReplacement } from '$lib/foods/food-replacement';
  import { diaryQueue, diaryTime } from '$lib/diary/diary-queue';
  import {
    clockTime,
    queuedNewFood,
    saveAction,
    savedOnlyDestination,
  } from '$lib/foods/custom-food-save';
  let replaceId = $state('');
  // The diary day the editor was opened for, if any.
  let diaryDate = $state<string | null>(null);
  import { api, localDay } from '$lib/api';
  import { applyLabelNutrients, labelToPer100 } from '$lib/foods/label';
  import {
    buildPortions,
    parseServingName,
    type MeasureInput,
  } from '$lib/foods/custom-portions';
  import { isMassOnly } from '$lib/foods/portions';
  import ServingUnitPicker from '$lib/foods/ServingUnitPicker.svelte';
  import PortionReference from '$lib/foods/PortionReference.svelte';
  import type { PortionReference as Reference } from '$lib/foods/serving-lookup';
  let portionReference = $state<Reference | null>(null);
  import { readPhoto } from '$lib/ui/photo';
  import AiWorking from '$lib/ai/AiWorking.svelte';
  import {
    customFoodImportDraft,
    type CustomFoodImport,
  } from '$lib/foods/custom-food-import';
  import type { StagedItem } from '$lib/foods/library';
  let stagingId = $state('');
  let original = $state<CustomFoodImport | null>(null);
  let loading = $state(true);

  interface Definition {
    key: string;
    name: string;
    unit: string;
  }
  const common = new Set([
    'energy',
    'fat',
    'saturated_fat',
    'trans_fat',
    'carbohydrate',
    'fibre',
    'sugars',
    'protein',
    'cholesterol',
    'sodium',
    'potassium',
    'calcium',
    'iron',
  ]);
  let definitions = $state<Definition[]>([]);
  let date = $state('');
  let time = $state('');
  let barcode = $state('');
  let name = $state('');
  let brand = $state('');
  let serving = $state<MeasureInput>({ quantity: 1, label: 'serving' });
  let equivalents = $state<MeasureInput[]>([{ quantity: 0, label: 'g' }]);
  const suggestedLabels = [
    'g',
    'oz',
    'mL',
    'tsp',
    'tbsp',
    'cup',
    'serving',
    'portion',
    'can',
    'bottle',
    'container',
    'scoop',
    'piece',
    'slice',
    'bar',
    'egg',
  ];
  function updateEquivalent(index: number, change: Partial<MeasureInput>) {
    equivalents = equivalents.map((measure, position) =>
      position === index ? { ...measure, ...change } : measure,
    );
  }
  function updateServingLabel(label: string) {
    if (
      ['g', 'oz'].includes(label.trim().toLowerCase()) &&
      equivalents.length === 1 &&
      equivalents[0].label === 'g' &&
      equivalents[0].quantity === 0
    )
      equivalents = [];
    serving = { ...serving, label };
  }
  let values = $state<Record<string, string>>({});
  let error = $state('');
  let busy = $state(false);
  let scanning = $state(false);
  let describingLabel = $state(false);
  let labelText = $state('');
  let filledKeys = $state<string[]>([]);
  let editId = $state('');
  let reviseHistory = $state(true);
  let scanNotice = $state('');
  let video: HTMLVideoElement;
  let stream: MediaStream | undefined;
  let cameraActive = $state(false);
  let cameraStarting = $state(false);
  let mounted = false;
  let cameraRequest = 0;

  function stopCamera() {
    cameraRequest++;
    cameraActive = false;
    cameraStarting = false;
    stream?.getTracks().forEach((track) => track.stop());
    stream = undefined;
    if (video) video.srcObject = null;
  }

  async function startCamera() {
    if (cameraActive || cameraStarting) return;
    error = '';
    if (!navigator.mediaDevices?.getUserMedia) {
      error =
        'Camera access requires HTTPS (or localhost) and a supported browser.';
      return;
    }
    cameraStarting = true;
    const request = ++cameraRequest;
    try {
      const opened = await navigator.mediaDevices.getUserMedia({
        audio: false,
        video: { facingMode: { ideal: 'environment' }, width: { ideal: 1920 } },
      });
      if (!mounted || request !== cameraRequest) {
        opened.getTracks().forEach((track) => track.stop());
        return;
      }
      stream = opened;
      video.srcObject = opened;
      await video.play();
      if (!mounted || request !== cameraRequest) return;
      cameraActive = true;
    } catch (cause) {
      if (request === cameraRequest) {
        stopCamera();
        error =
          cause instanceof Error ? cause.message : 'Could not open camera';
      }
    } finally {
      if (request === cameraRequest) cameraStarting = false;
    }
  }

  async function captureLabel() {
    if (!cameraActive || busy || !video.videoWidth || !video.videoHeight)
      return;
    try {
      const canvas = document.createElement('canvas');
      canvas.width = Math.min(video.videoWidth, 1920);
      canvas.height = Math.round(
        (canvas.width * video.videoHeight) / video.videoWidth,
      );
      const context = canvas.getContext('2d');
      if (!context) throw new Error('Could not capture photo');
      context.drawImage(video, 0, 0, canvas.width, canvas.height);
      const blob = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob(resolve, 'image/jpeg', 0.9),
      );
      if (!blob) throw new Error('Could not capture photo');
      stopCamera();
      await extractLabel(
        new File([blob], 'nutrition-label.jpg', { type: 'image/jpeg' }),
      );
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not capture photo';
    }
  }

  async function extractLabel(file: File) {
    busy = true;
    scanning = true;
    error = '';
    scanNotice = '';
    filledKeys = [];
    try {
      const image = await readPhoto(file);
      const draft = await api<{
        name: string;
        brand: string | null;
        serving_quantity: number;
        serving_unit: string;
        serving_grams: number;
        nutrients: Record<string, number>;
      }>('/label-scan', {
        method: 'POST',
        ...json({ image }),
      });
      name = draft.name || name;
      brand = draft.brand || brand;
      serving = { quantity: draft.serving_quantity, label: draft.serving_unit };
      equivalents = ['g', 'oz'].includes(draft.serving_unit.toLowerCase())
        ? []
        : [{ quantity: draft.serving_grams, label: 'g' }];
      values = Object.fromEntries(
        Object.entries(draft.nutrients).map(([key, value]) => [
          key,
          String(value),
        ]),
      );
      scanNotice =
        'Draft extracted. Check every field against the photo, add the serving weight if missing, then save.';
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not read label';
    } finally {
      scanning = false;
      busy = false;
    }
  }

  async function describeLabel() {
    if (busy || loading || !labelText.trim()) return;
    stopCamera();
    busy = true;
    describingLabel = true;
    error = '';
    scanNotice = '';
    filledKeys = [];
    try {
      const draft = await api<{ nutrients: Record<string, number> }>(
        '/label-describe',
        {
          method: 'POST',
          ...json({ text: labelText.trim() }),
        },
      );
      if (!mounted) return;
      values = applyLabelNutrients(values, draft.nutrients);
      filledKeys = Object.keys(draft.nutrients);
      scanNotice =
        'Nutrient fields filled from your transcript. Unmentioned fields and serving details are unchanged. Check every amount and unit against the label before saving.';
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Could not read label description';
    } finally {
      describingLabel = false;
      busy = false;
    }
  }

  function scanLabel(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) {
      stopCamera();
      void extractLabel(file);
    }
    input.value = '';
  }

  onMount(() => {
    mounted = true;
    const params = new URLSearchParams(window.location.search);
    diaryDate = params.get('date');
    date = diaryDate || localDay(new Date());
    time = params.get('time') || '';
    replaceId = params.get('replace') || '';
    barcode = params.get('barcode') || '';
    name = params.get('name') || '';
    brand = params.get('brand') || '';
    editId = params.get('edit') || '';
    stagingId = params.get('staging') || '';
    // The label-scan option opens the camera without a further tap.
    if (params.get('scan') === 'label') void startCamera();
    if (stagingId) {
      api<StagedItem>(`/library/staging/${encodeURIComponent(stagingId)}`)
        .then((item) => {
          if (
            item.category !== 'custom' ||
            item.food_id ||
            item.state !== 'needs_review'
          )
            throw new Error(
              'This import is no longer available for correction.',
            );
          original = JSON.parse(item.payload) as CustomFoodImport;
          const draft = customFoodImportDraft(original);
          name = draft.name;
          serving = draft.serving;
          equivalents = draft.equivalents;
          values = draft.values;
        })
        .catch((cause) => {
          error =
            cause instanceof Error ? cause.message : 'Could not load import';
        })
        .finally(() => {
          loading = false;
        });
    }
    if (editId) {
      api<CustomFoodImport | null>(
        `/library/foods/${encodeURIComponent(editId)}/import`,
      )
        .then((row) => {
          original = row;
        })
        .catch((cause) => {
          error =
            cause instanceof Error
              ? cause.message
              : 'Could not load import reference';
        });
    }
    const from = editId || params.get('from');
    if (from && !stagingId) {
      loadFoodDetail(from)
        .then((food) => {
          portionReference = food.portion_reference;
          const labelPortion =
            food.portions.find(
              (p) => p.is_label_serving && !isMassOnly(p.name),
            ) ||
            food.portions.find(
              (p) =>
                !['1 g', '1 oz', '100 g'].includes(p.name) &&
                !isMassOnly(p.name),
            );
          const mass = labelPortion?.grams ?? 100;
          serving = parseServingName(labelPortion?.name ?? '1 serving');
          const measuredMass = ['g', 'oz'].includes(
            serving.label.toLowerCase(),
          );
          const real = food.portions.filter(
            (p) => !['1 g', '1 oz', '100 g'].includes(p.name),
          );
          const volume = real.find((p) => /^1 mL$/i.test(p.name));
          equivalents = [
            ...(measuredMass ? [] : [{ quantity: mass, label: 'g' }]),
            ...(volume ? [{ quantity: mass / volume.grams, label: 'mL' }] : []),
            ...real
              .filter(
                (p) =>
                  p !== labelPortion &&
                  !/^(?:1 mL|1 tsp|1 tbsp|1 cup)$/i.test(p.name) &&
                  Math.abs(p.grams - mass) < 0.001 &&
                  !['g', 'oz'].includes(
                    parseServingName(p.name).label.toLowerCase(),
                  ),
              )
              .map((p) => parseServingName(p.name)),
          ];
          if (editId) {
            name = food.name;
            brand = food.brand || '';
            barcode = food.barcodes[0] || '';
          }
          values = Object.fromEntries(
            food.nutrients.map((n) => [
              n.key,
              String(Number(((n.amount_per_100g * mass) / 100).toFixed(6))),
            ]),
          );
        })
        .catch((cause) => {
          error =
            cause instanceof Error
              ? cause.message
              : 'Could not load original food';
        })
        .finally(() => {
          loading = false;
        });
    } else if (!stagingId) {
      loading = false;
    }
    api<Definition[]>('/nutrients')
      .then((found) => {
        definitions = found;
      })
      .catch((cause) => {
        error =
          cause instanceof Error
            ? cause.message
            : 'Could not load nutrient fields';
      });
    return () => {
      mounted = false;
      stopCamera();
    };
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (loading || (stagingId && !original)) return;
    const action = saveAction(event.submitter);
    const logTime = time || clockTime();
    busy = true;
    error = '';
    try {
      if (action === 'queue') {
        // Check the queue and time before creating the food, so a failure
        // cannot leave a duplicate behind on retry.
        diaryQueue.hydrate(sessionStorage);
        if ($diaryQueue.busy)
          throw new Error('Wait for queued foods to finish logging.');
        diaryTime(date, logTime);
      }
      const portions = buildPortions(serving, equivalents);
      const nutrients = labelToPer100(values, portions[0].grams);
      const food = {
        name: name.trim(),
        brand: brand.trim() || null,
        nutrients,
        portions,
        barcodes: barcode ? [barcode] : [],
      };
      if (editId) {
        await api<void>(`/custom-foods/${encodeURIComponent(editId)}`, {
          method: 'PUT',
          ...json({ ...food, revise_history: reviseHistory }),
        });
        await goto('/library/custom');
      } else {
        const created = await api<{ id: string }>('/custom-foods', {
          method: 'POST',
          ...json({ ...food, staging_id: stagingId || undefined }),
        });
        if (stagingId) {
          await goto('/library/custom');
          return;
        }
        if (action === 'save') {
          await goto(savedOnlyDestination(diaryDate));
          return;
        }
        if (action === 'queue') {
          const detail = await loadFoodDetail(created.id);
          diaryQueue.add([queuedNewFood(created.id, detail, date, logTime)]);
          // Food search shows the queue and keeps the time for more items.
          await goto(
            withDiaryTime(`/foods?date=${encodeURIComponent(date)}`, logTime),
          );
          return;
        }
        await goto(
          withReplacement(
            `/foods?date=${date}&selected=${encodeURIComponent(created.id)}&name=${encodeURIComponent(name.trim())}`,
            replaceId,
            time,
          ),
        );
      }
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not save food';
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head
  ><title
    >{editId || stagingId ? 'Edit' : 'Create'} food · Macro Tracker</title
  ></svelte:head
>
<main>
  <AppHeader title={editId || stagingId ? 'Edit food' : 'Create food'} {date} />
  <p>
    <a
      href={withReplacement(
        editId || stagingId
          ? '/library/custom'
          : date
            ? `/foods?date=${date}`
            : '/foods',
        replaceId,
        time,
      )}>Cancel</a
    >
  </p>
  {#if portionReference}<PortionReference reference={portionReference} />{/if}
  <p>
    Copy amounts from the Nutrition Facts label <strong>per serving</strong>.
    Leave an unknown nutrient blank; enter 0 only when the label says zero.
  </p>
  <section class="card">
    <h2>Scan Nutrition Facts</h2>
    <p>
      Take a photo of the label with your camera, or choose an existing JPEG,
      PNG or WebP photo.
    </p>
    <video
      bind:this={video}
      playsinline
      muted
      aria-label="Nutrition label camera preview"
      hidden={!cameraActive && !cameraStarting}
    ></video>
    {#if cameraActive}
      <button
        class="action"
        type="button"
        onclick={captureLabel}
        disabled={busy}>Capture label</button
      >
      <button class="quiet" type="button" onclick={stopCamera}
        >Stop camera</button
      >
    {:else}
      <button
        class="action"
        type="button"
        onclick={startCamera}
        disabled={busy || cameraStarting}
        >{cameraStarting ? 'Opening camera…' : 'Open camera'}</button
      >
    {/if}
    <label
      >Or choose a photo
      <input
        type="file"
        accept="image/jpeg,image/png,image/webp"
        onchange={scanLabel}
        disabled={busy}
      />
    </label>
    <p>
      The AI drafts the fields below; nothing is saved until you review and
      submit. Keep the barcode you scanned separately.
    </p>
  </section>
  <section class="card">
    <h2>Describe Nutrition Facts</h2>
    <p>
      Tap the text box and use your keyboard’s microphone to dictate the label,
      or type/paste the amounts. Review the transcript, then fill the nutrient
      fields with AI. Uses your label-parsing AI setting.
    </p>
    <p>
      Read amounts <strong>per label serving</strong> and include units, not just
      percent daily values. Enter the serving quantity and equivalent weight in the
      form below separately. Unmentioned nutrient fields stay unchanged.
    </p>
    <label class="description-field" for="label-transcript"
      >Label transcript
      <textarea
        id="label-transcript"
        rows="8"
        maxlength="10000"
        bind:value={labelText}
        disabled={busy || loading}
        placeholder="Per serving: 150 calories, fat 5 grams, saturated fat 1 gram, carbohydrate 20 grams, fibre 3 grams, protein 6 grams, sodium 200 milligrams."
        aria-describedby="label-dictation-help"></textarea>
    </label>
    <p id="label-dictation-help">
      If your keyboard has no microphone, type or paste the label text instead.
      Nothing is saved or logged by this step.
    </p>
    <button
      class="action"
      type="button"
      onclick={describeLabel}
      disabled={busy || loading || !definitions.length || !labelText.trim()}
      >Fill nutrient fields with AI</button
    >
  </section>
  {#if scanning}<AiWorking label="AI is scanning the nutrition label…" />{/if}
  {#if describingLabel}<AiWorking
      label="AI is reading your label description…"
    />{/if}
  {#if scanNotice}<p role="status">
      {scanNotice}
      {#if filledKeys.length}
        Updated: {filledKeys
          .map(
            (key) =>
              definitions.find((definition) => definition.key === key)?.name ??
              key,
          )
          .join(', ')}.{/if}
    </p>{/if}
  <p>
    If correcting an existing listing, its values and serving are prefilled as a
    starting point. Check every field against the product label; changing the
    serving weight does not automatically rescale the amounts you enter below.
  </p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if loading}<p role="status">Loading food…</p>{/if}
  {#if original}
    <section class="card">
      <h2>Original MacroFactor import</h2>
      <p>
        This read-only reference is preserved when you save corrections. Amounts
        below are for the exported serving, not per 100 g.
      </p>
      <p>
        <strong>{original.name}</strong> · {original.servings}
        {original.serving || 'serving'} · {original.grams ?? 'Unknown'} g
      </p>
      <table>
        <thead><tr><th>Nutrient</th><th>Exported amount</th></tr></thead>
        <tbody
          >{#each Object.entries(original.nutrients) as [key, amount]}
            {@const definition = definitions.find(
              (nutrient) => nutrient.key === key,
            )}
            <tr
              ><th scope="row">{definition?.name ?? key}</th><td
                >{amount} {definition?.unit ?? ''}</td
              ></tr
            >
          {/each}</tbody
        >
      </table>
    </section>
  {/if}
  <form onsubmit={save}>
    <section class="card">
      <label>Food name <input required bind:value={name} /></label>
      <label>Brand <input bind:value={brand} /></label>
      <label
        >Barcode (optional) <input
          inputmode="numeric"
          bind:value={barcode}
        /></label
      >
      <h2>Serving from the nutrition label</h2>
      <p>
        What amount do the Nutrition Facts below describe? Enter an amount and
        choose a unit, or select Custom label to type your own.
      </p>
      <div class="measure-fields">
        <label
          >{['g', 'oz'].includes(serving.label.trim().toLowerCase())
            ? 'Serving weight'
            : 'Serving quantity'}
          <input
            type="number"
            min="0.0001"
            step="any"
            required
            value={serving.quantity}
            oninput={(event) =>
              (serving = {
                ...serving,
                quantity: Number(event.currentTarget.value),
              })}
          /></label
        >
        <ServingUnitPicker
          value={serving.label}
          options={suggestedLabels}
          caption="Serving unit or label"
          onChange={updateServingLabel}
        />
      </div>
      <p>
        For multiple items, enter their count and label (for example, 19 chips)
        and an equivalent weight (50 g). Saving also adds a single-item portion
        (1 chip), so you can log any number of items with proportionate nutrition.
      </p>
      <h3>Equivalent measures</h3>
      <p>
        Each row describes <strong>the same amount of food</strong> as the serving
        above. For example: 1 can = 250 mL = 260 g. Add a weight in g or oz unless
        the serving itself is a weight.
      </p>
      {#each equivalents as measure, index (index)}
        <div class="measure-row">
          <div class="measure-fields">
            <label
              >{['g', 'oz'].includes(measure.label.trim().toLowerCase())
                ? 'Equivalent weight'
                : 'Equivalent quantity'}
              <input
                type="number"
                min="0.0001"
                step="any"
                required
                value={measure.quantity || ''}
                oninput={(event) =>
                  updateEquivalent(index, {
                    quantity: Number(event.currentTarget.value),
                  })}
              /></label
            >
            <ServingUnitPicker
              value={measure.label}
              options={suggestedLabels}
              caption="Unit or label"
              onChange={(label) => updateEquivalent(index, { label })}
            />
          </div>
          <EditDeleteAction
            kind="delete"
            label="Remove measure"
            ariaLabel={`Remove measure ${index + 1}`}
            onclick={() =>
              (equivalents = equivalents.filter(
                (_, position) => position !== index,
              ))}
          />
        </div>
      {/each}
      <button
        class="quiet"
        type="button"
        onclick={() =>
          (equivalents = [...equivalents, { quantity: 0, label: 'mL' }])}
        >+ Add equivalent measure</button
      >
      <p>
        A volume is never assumed to weigh the same number of grams. Pair a
        volume with a measured g/oz weight to enable mL, tsp (5 mL), tbsp (15
        mL), and metric cup (250 mL) portions.
      </p>
    </section>
    {#if definitions.length}
      <section class="card">
        <h2>Nutrition Facts · per serving</h2>
        {#each definitions.filter( (n) => common.has(n.key) ) as nutrient (nutrient.key)}
          <label
            >{nutrient.name} ({nutrient.unit})
            <input
              type="number"
              min="0"
              step="any"
              inputmode="decimal"
              value={values[nutrient.key] ?? ''}
              oninput={(event) => {
                values = {
                  ...values,
                  [nutrient.key]: event.currentTarget.value,
                };
              }}
            />
          </label>
        {/each}
      </section>
      <details class="card">
        <summary>More nutrients</summary>
        {#each definitions.filter((n) => !common.has(n.key)) as nutrient (nutrient.key)}
          <label
            >{nutrient.name} ({nutrient.unit})
            <input
              type="number"
              min="0"
              step="any"
              inputmode="decimal"
              value={values[nutrient.key] ?? ''}
              oninput={(event) => {
                values = {
                  ...values,
                  [nutrient.key]: event.currentTarget.value,
                };
              }}
            />
          </label>
        {/each}
      </details>
    {/if}
    {#if editId}<section class="card">
        <p>
          Saving an imported food moves it to Custom foods and out of the import
          search source. Opening this editor without saving leaves it imported.
        </p>
        <p>
          <strong>History warning:</strong> changing this food can recalculate previously
          logged nutrients and all affected expenditure estimates. Prior named servings
          with the same name use the revised serving weight; direct gram logs stay
          unchanged.
        </p>
        <label
          ><input type="checkbox" bind:checked={reviseHistory} /> Edit prior entries
          (default)</label
        >
        <p>Uncheck to keep their nutrient snapshots unchanged.</p>
      </section>{/if}
    <div class="save-actions">
      <button
        class="action"
        type="submit"
        value="log"
        disabled={busy ||
          loading ||
          !definitions.length ||
          (!!stagingId && !original)}
        >{editId
          ? 'Save changes'
          : stagingId
            ? 'Save corrected food'
            : 'Save and log food'}</button
      >
      {#if !editId && !stagingId && !replaceId}
        <button
          class="action secondary-save"
          type="submit"
          value="queue"
          disabled={busy ||
            loading ||
            !definitions.length ||
            $diaryQueue.busy}>Save and queue</button
        >
        <button
          class="action secondary-save"
          type="submit"
          value="save"
          disabled={busy || loading || !definitions.length}
          >Save without logging</button
        >
      {/if}
    </div>
    {#if !editId && !stagingId && !replaceId}<p>
        Save and queue adds one default serving to the queue for {date} at {time ||
          'the current time'}, then returns to food search so you can add more
        items for that time before logging them together.
      </p>{/if}
  </form>
</main>

<style>
  .save-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
  }
  .save-actions .action {
    flex: 1 1 12rem;
    width: auto;
  }
  .secondary-save {
    background: var(--surface);
    border-color: var(--hairline-strong);
    color: var(--ink);
    box-shadow: var(--shadow-sm);
  }
  .secondary-save:hover:not(:disabled) {
    background: var(--surface-2);
  }
</style>
