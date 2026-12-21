<script lang="ts">
  import { recipeMacroDisplay } from '$lib/foods/nutrition';
  import {
    writeRecipeDraft,
    consumeRecipeReview,
    consumeDiaryRecipe,
  } from '$lib/recipes/recipe-handoff';
  import { json } from '$lib/api';
  import EditDeleteAction from '$lib/ui/EditDeleteAction.svelte';
  import { onDestroy, onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import FoodSearch from '$lib/foods/FoodSearch.svelte';
  import BarcodeScanner from '$lib/foods/BarcodeScanner.svelte';
  import LastUsed from '$lib/foods/LastUsed.svelte';
  import { api } from '$lib/api';
  import {
    preferredBarcodeMatch,
    type Food,
    type Results,
  } from '$lib/foods/food-search';
  import { readPhoto } from '$lib/ui/photo';
  import { storeRecipePhoto, takeRecipePhoto } from '$lib/recipes/recipe-photo-draft';
  import { forPortion, type NutrientPer100g } from '$lib/foods/nutrition';
  import {
    ingredientNutritionIssues,
    recipeNutrition,
  } from '$lib/recipes/recipe-nutrition';
  import PortionPicker from '$lib/foods/PortionPicker.svelte';
  import IngredientCopy from '$lib/recipes/IngredientCopy.svelte';
  import PortionReference from '$lib/foods/PortionReference.svelte';
  import {
    describedSelection,
    baseMeasure,
    recordedSelection,
    selectedMeasure,
    type PortionReference as Reference,
  } from '$lib/foods/serving-lookup';
  import type { MeasureInput } from '$lib/foods/custom-portions';
  import {
    importTandoor,
    searchTandoor,
    tandoorStatus,
    tandoorUpdate,
    updateNotice,
    type TandoorFound,
    type TandoorLink,
  } from '$lib/tandoor/tandoor';
  import { initialPortion, type Portion } from '$lib/foods/portions';
  import {
    loadFoodDetail,
    createFoodDetailRequests,
    createFoodDetailReader,
    selectedFoodMass,
  } from '$lib/foods/food-detail';
  let mealTime = $state('');

  type RecipeSource =
    { kind: 'url'; url: string } | { kind: 'photo'; image: string };
  type IngredientSource = { text: string; grams: number | null };
  type Ingredient = {
    food_id: string;
    name: string;
    brand?: string | null;
    grams: number;
    text?: string;
    source?: IngredientSource | null;
    /** The source's recorded amount, converted with the matched food's portions. */
    measure?: MeasureInput | null;
    portionId: string;
    quantity: number;
    portions: Portion[];
    showNutrition: boolean;
    portionReference?: Reference | null;
    matches: Food[];
    lookup: string;
    results: Results | null;
  };
  type Proposal = {
    name: string;
    servings: number;
    ingredients: {
      text: string;
      search: string;
      grams: number;
      measure?: { amount: number; unit: string };
      /** Set for unchanged lines of a pulled update: the reviewed mass. */
      reviewed_grams?: number;
      matches: Food[];
    }[];
  };
  type ProposalIngredient = Proposal['ingredients'][number];
  let id = $state('');
  let name = $state('');
  let cookedGrams = $state(0);
  let yieldEdited = $state(false);
  let servings = $state(1);
  let itemLabel = $state('');
  let itemCount = $state(12);
  let itemsPerServing = $state(3);
  const recipeServings = $derived(
    itemLabel.trim() ? itemCount / itemsPerServing : servings,
  );
  let ingredients = $state<Ingredient[]>([]);
  const readIngredient = createFoodDetailReader();
  const portionRequests = createFoodDetailRequests<Ingredient>(readIngredient);
  onDestroy(() => portionRequests.invalidate());
  let exportNotes = $state('');
  let original: unknown = undefined;
  let stagingId = '';
  let wholeNutrition = $state<NutrientPer100g[]>([]);
  let savedGrams = $state(0);
  let nutritionBasis = $state('ingredients');
  let useIngredientNutrition = $state(false);
  let query = $state('');
  let results = $state<Results | null>(null);
  let scanning = $state(false);
  // Set while the search shows several matches for this barcode.
  let scannedBarcode = $state('');
  let missingBarcode = $state('');
  let scanNotice = $state('');
  let scanError = $state('');
  let reviseHistory = $state(false);
  let busy = $state(false);
  let error = $state('');
  let url = $state('');
  let importNotice = $state('');
  let importSource = $state<RecipeSource | null>(null);
  let tandoorConnected = $state(false);
  let tandoorReference = $state('');
  let tandoorQuery = $state('');
  let tandoorResults = $state<TandoorFound[] | null>(null);
  /** Set by a Tandoor import; links the recipe when it is first saved. */
  let tandoorLink = $state<TandoorLink | null>(null);
  /** A pulled Tandoor version under review; saving approves it. */
  let tandoorUpdateId = $state('');
  let referenceUrl = $state('');
  let savedReferenceUrl = $state('');
  let referenceBusy = $state(false);
  let referenceNotice = $state('');
  let nutrition = $state<Record<string, NutrientPer100g[]>>({});
  const pendingNutrition = new Set<string>();
  let failedNutrition = $state<Record<string, boolean>>({});
  const previewNutrition = $derived(
    nutritionBasis === 'exported' && !useIngredientNutrition
      ? wholeNutrition.map((nutrient) => ({
          ...nutrient,
          amount_per_100g:
            (nutrient.amount_per_100g * savedGrams) / cookedGrams,
        }))
      : recipeNutrition(
          ingredients.map((item) => ({
            grams: ingredientGrams(item),
            nutrients: nutrition[item.food_id],
          })),
          cookedGrams,
        ),
  );
  const previewReady = $derived(
    Number.isFinite(cookedGrams) &&
      cookedGrams > 0 &&
      Number.isFinite(recipeServings) &&
      recipeServings > 0 &&
      (nutritionBasis === 'exported' && !useIngredientNutrition
        ? wholeNutrition.length > 0
        : previewNutrition.length > 0),
  );
  const macros = recipeMacroDisplay;
  const nutritionIssues = $derived(
    ingredientNutritionIssues(
      ingredients.map((item) => ({
        name: item.name || item.text || '',
        foodId: item.food_id,
        nutrients: nutrition[item.food_id],
        failed: failedNutrition[item.food_id],
      })),
      macros,
    ),
  );

  function ingredientAmount(item: Ingredient) {
    const portion = item.portions.find((p) => p.id === item.portionId);
    if (!portion) return `${display(ingredientGrams(item))} g`;
    if (portion.id === '1g') return `${display(item.quantity)} g`;
    if (portion.id === '1oz') return `${display(item.quantity)} oz`;
    if (/^1(?:\.0+)?\s*ml$/i.test(portion.name.trim()))
      return `${display(item.quantity)} mL`;
    return `${display(item.quantity)} × ${portion.name}`;
  }

  function display(value: number | undefined) {
    return value === undefined || !Number.isFinite(value)
      ? '—'
      : Number(value.toFixed(1)).toString();
  }
  async function loadNutrition(foodId: string, retry = false) {
    if (
      nutrition[foodId] ||
      pendingNutrition.has(foodId) ||
      (failedNutrition[foodId] && !retry)
    )
      return;
    pendingNutrition.add(foodId);
    try {
      const detail = await readIngredient(foodId, { time: mealTime });
      nutrition = { ...nutrition, [foodId]: detail.nutrients };
      failedNutrition = { ...failedNutrition, [foodId]: false };
    } catch {
      failedNutrition = { ...failedNutrition, [foodId]: true };
    } finally {
      pendingNutrition.delete(foodId);
    }
  }
  $effect(() => {
    if (!yieldEdited)
      cookedGrams = ingredients.reduce(
        (total, item) => total + (ingredientGrams(item) || 0),
        0,
      );
  });
  $effect(() => {
    for (const ingredient of ingredients) {
      if (ingredient.food_id) void loadNutrition(ingredient.food_id);
    }
  });

  /** A recorded source unit that the matched food cannot express yet. */
  function missingEquivalent(item: Ingredient) {
    return (
      !!item.measure &&
      item.portions.length > 0 &&
      !describedSelection(item.portions, baseMeasure(item.measure))
    );
  }

  function ingredientGrams(item: Ingredient) {
    return selectedFoodMass(item.portions, item.portionId, Number(item.quantity), {
      flow: 'saved', grams: Number(item.grams),
    });
  }

  async function loadPortions(item: Ingredient, useDefault = false) {
    if (!item.food_id) return;
    const foodId = item.food_id;
    try {
      const detail = await portionRequests.load(item, foodId, {
        time: mealTime,
      });
      if (!detail || item.food_id !== foodId || !ingredients.includes(item))
        return;
      item.brand = detail.brand;
      item.portionReference = detail.portion_reference;
      item.portions = detail.portions;
      if (useDefault) {
        const initial = initialPortion(
          detail.portions,
          detail.default_portion_id,
          detail.default_quantity,
        );
        item.portionId = initial.id;
        item.quantity = initial.quantity;
      } else {
        const selection = recordedSelection(
          detail.portions,
          item.measure,
          item.grams,
        );
        item.portionId = selection.portionId;
        item.quantity = selection.quantity;
      }
    } catch {
      if (ingredients.includes(item))
        error = `Could not load portions for ${item.name}`;
    }
  }

  onMount(async () => {
    const now = new Date();
    mealTime = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
    const params = new URLSearchParams(window.location.search);
    id = params.get('edit') || '';
    if (!id)
      void tandoorStatus()
        .then((status) => (tandoorConnected = status.connected))
        .catch(() => {});
    let review;
    try {
      review = consumeRecipeReview<Ingredient>();
    } catch {
      error = 'Could not read described ingredients';
      return;
    }
    if (review) {
      try {
        const { draft } = review;
        name = draft.name || '';
        importNotice = draft.notice || '';
        importSource = draft.importSource || null;
        if (draft.photoDraftKey)
          importSource = {
            kind: 'photo',
            image: await takeRecipePhoto(draft.photoDraftKey),
          };
        original = draft.original;
        stagingId = draft.stagingId || '';
        tandoorLink = draft.tandoor ?? null;
        servings = draft.servings || 1;
        itemLabel = draft.itemLabel || '';
        itemCount = draft.itemCount ?? 12;
        itemsPerServing = draft.itemsPerServing ?? 3;
        ingredients = [
          ...(draft.ingredients || []),
          ...review.ingredients,
        ].map((item: Ingredient) => ({
          ...item,
          portions: item.portions || [],
          portionId: item.portionId || '1g',
          quantity: item.quantity ?? item.grams,
          showNutrition: item.showNutrition ?? true,
          matches: [],
          lookup: '',
          results: null,
        }));
        for (const item of ingredients)
          if (!item.portions.length) void loadPortions(item);
        if (draft.yieldEdited) {
          yieldEdited = true;
          cookedGrams = draft.cookedGrams;
        }
      } catch {
        error = 'Could not read described ingredients';
      }
      return;
    }
    if (!id) {
      try {
        const parsed = consumeDiaryRecipe();
        if (parsed) {
          const items = parsed.ingredients;
          ingredients = items.map((item) => ({
            ...item,
            portionId: '1g',
            quantity: item.grams,
            portions: [],
            showNutrition: true,
            matches: [],
            lookup: '',
            results: null,
          }));
          if (
            Number.isFinite(parsed.cookedGrams) &&
            parsed.cookedGrams > 0
          ) {
            yieldEdited = true;
            cookedGrams = parsed.cookedGrams;
          }
          for (const item of ingredients) void loadPortions(item);
          importNotice =
            'Review ingredient weights and adjust the cooked yield if needed.';
        }
      } catch {
        error = 'Could not read the selected diary items';
      }
      const queued = params.get('tandoorImport');
      if (queued && !ingredients.length) void importFromTandoor(queued);
      return;
    }
    try {
      const detail = await api<{
        name: string;
        cooked_grams: number;
        servings: number;
        item_yield: { label: string; count: number } | null;
        import_source: RecipeSource | null;
        reference_url: string | null;
        ingredients: Ingredient[];
        export_notes: string;
        nutrition_basis: string;
      }>(`/recipes/${encodeURIComponent(id)}`);
      yieldEdited = true;
      name = detail.name;
      cookedGrams = detail.cooked_grams;
      exportNotes = detail.export_notes;
      nutritionBasis = detail.nutrition_basis;
      importSource = detail.import_source;
      referenceUrl = savedReferenceUrl = detail.reference_url || '';
      itemLabel = detail.item_yield?.label || '';
      itemCount = detail.item_yield?.count ?? 12;
      itemsPerServing = itemCount / detail.servings;
      servings = detail.servings;
      ingredients = detail.ingredients.map((item) => ({
        ...item,
        portionId: '1g',
        quantity: item.grams,
        portions: [],
        showNutrition: true,
        matches: [],
        lookup: '',
        results: null,
      }));
      for (const item of ingredients) void loadPortions(item);
      const food = await loadFoodDetail(id);
      wholeNutrition = food.nutrients;
      savedGrams = detail.cooked_grams;
      const updateId = params.get('tandoorUpdate');
      if (updateId) await applyTandoorUpdate(updateId);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not load recipe';
    }
  });

  function applyProposal(proposal: Proposal, source: RecipeSource) {
    portionRequests.invalidate();
    importSource = source;
    tandoorLink = null;
    name = proposal.name;
    servings = proposal.servings || 1;
    yieldEdited = false;
    itemLabel = '';
    ingredients = proposal.ingredients.map(proposalIngredient);
    for (const item of ingredients) void loadPortions(item);
    importNotice =
      'Review each catalogue match and weight. Adjust the cooked yield if needed.';
  }

  /** Reviewed lines keep their mass; others start from the source's measure. */
  function proposalIngredient(item: ProposalIngredient): Ingredient {
    const grams = item.reviewed_grams ?? item.grams;
    return {
      food_id: item.matches[0]?.id || '',
      name: item.matches[0]?.name || '',
      brand: item.matches[0]?.brand,
      grams,
      portionId: '1g',
      quantity: grams,
      portions: [],
      showNutrition: true,
      text: item.text,
      source: { text: item.text, grams: item.grams > 0 ? item.grams : null },
      measure:
        item.reviewed_grams == null && item.measure
          ? { quantity: item.measure.amount, label: item.measure.unit }
          : null,
      matches: item.matches,
      lookup: item.search,
      results: null,
    };
  }

  /** Load a pulled Tandoor version over the saved recipe for review. */
  async function applyTandoorUpdate(updateId: string) {
    const update = await tandoorUpdate<ProposalIngredient>(updateId);
    if (update.food_id !== id)
      throw new Error('This Tandoor update belongs to another recipe.');
    const { proposal } = update;
    portionRequests.invalidate();
    tandoorUpdateId = update.id;
    reviseHistory = update.revise_history;
    name = proposal.name;
    if (proposal.servings > 0 && !itemLabel.trim()) servings = proposal.servings;
    ingredients = [
      ...proposal.ingredients.map(proposalIngredient),
      ...proposal.local.map((item) => ({
        food_id: item.food_id,
        name: item.name,
        grams: item.grams,
        portionId: '1g',
        quantity: item.grams,
        portions: [],
        showNutrition: true,
        matches: [],
        lookup: '',
        results: null,
      })),
    ];
    for (const item of ingredients) void loadPortions(item);
    importNotice = updateNotice(proposal, cookedGrams);
  }

  async function importUrl(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = '';
    importNotice = '';
    try {
      const sourceUrl = url;
      const proposal = await api<Proposal>('/recipes/import-url', {
        method: 'POST',
        ...json({ url: sourceUrl }),
      });
      applyProposal(proposal, { kind: 'url', url: sourceUrl });
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not import recipe';
    } finally {
      busy = false;
    }
  }

  async function importFromTandoor(reference: string) {
    busy = true;
    error = '';
    importNotice = '';
    try {
      const proposal = await importTandoor<Proposal>(reference);
      applyProposal(proposal, { kind: 'url', url: proposal.url });
      tandoorLink = proposal.tandoor;
      tandoorResults = null;
      importNotice =
        'Review each catalogue match and amount. Amounts keep the units recorded in Tandoor; foods without that unit need a weight. Adjust the cooked yield if needed.';
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Could not import the Tandoor recipe';
    } finally {
      busy = false;
    }
  }

  async function findTandoorRecipes(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = '';
    try {
      tandoorResults = await searchTandoor(tandoorQuery);
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not search Tandoor';
    } finally {
      busy = false;
    }
  }

  async function importPhoto(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    busy = true;
    error = '';
    importNotice = '';
    try {
      const image = await readPhoto(file);
      const proposal = await api<Proposal>('/recipes/import-photo', {
        method: 'POST',
        ...json({ image }),
      });
      applyProposal(proposal, { kind: 'photo', image });
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Could not read cookbook photo';
    } finally {
      busy = false;
      input.value = '';
    }
  }

  function selectIngredient(index: number, food: Food) {
    portionRequests.invalidate(ingredients[index]);
    ingredients = ingredients.map((item, i) =>
      i === index
        ? {
            ...item,
            food_id: food.id,
            name: food.name,
            brand: food.brand,
            grams: ingredientGrams(item),
            portions: [],
            portionId: '1g',
            quantity: ingredientGrams(item),
            results: null,
          }
        : item,
    );
    void loadPortions(ingredients[index]);
  }

  async function describeIngredients() {
    try {
      const photoDraftKey =
        importSource?.kind === 'photo'
          ? await storeRecipePhoto(importSource.image)
          : null;
      writeRecipeDraft({
        name,
        servings,
        itemLabel,
        itemCount,
        itemsPerServing,
        cookedGrams,
        yieldEdited,
        ingredients,
        notice: importNotice,
        importSource: importSource?.kind === 'url' ? importSource : null,
        photoDraftKey,
        original,
        stagingId,
        tandoor: tandoorLink,
      });
      await goto('/describe?recipe=1');
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Could not preserve the recipe draft';
    }
  }

  function add(food: Food) {
    const item: Ingredient = {
      food_id: food.id,
      name: food.name,
      brand: food.brand,
      grams: 100,
      portionId: '1g',
      quantity: 100,
      portions: [],
      showNutrition: true,
      matches: [],
      lookup: '',
      results: null,
    };
    ingredients = [...ingredients, item];
    void loadPortions(ingredients[ingredients.length - 1], true);
    query = '';
    results = null;
    scannedBarcode = '';
  }

  function clearScanMessages() {
    missingBarcode = '';
    scanNotice = '';
    scanError = '';
  }

  function startScan() {
    clearScanMessages();
    scannedBarcode = '';
    scanning = true;
  }

  /** Add the preferred match, offer several to choose from, or report none. */
  async function addScanned(code: string) {
    scanning = false;
    try {
      const matches = await api<Food[]>(
        `/foods/barcode/${encodeURIComponent(code)}`,
      );
      const preferred = preferredBarcodeMatch(matches);
      if (preferred) {
        add(preferred);
        scanNotice = `Added ${preferred.name}. Adjust its amount below.`;
      } else if (matches.length) {
        query = '';
        scannedBarcode = code;
        results = { custom: matches, common: [], branded: [] };
      } else missingBarcode = code;
    } catch (cause) {
      scanError =
        cause instanceof Error ? cause.message : 'Barcode lookup failed';
    }
  }

  async function saveReferenceUrl(event: SubmitEvent) {
    event.preventDefault();
    referenceBusy = true;
    referenceNotice = '';
    error = '';
    try {
      const value = referenceUrl.trim();
      await api<void>(`/recipes/${encodeURIComponent(id)}/reference-url`, {
        method: 'PUT',
        ...json({ url: value }),
      });
      referenceUrl = savedReferenceUrl = value;
      referenceNotice = value ? 'Recipe URL saved.' : 'Recipe URL removed.';
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not save recipe URL';
    } finally {
      referenceBusy = false;
    }
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = '';
    try {
      const recipe = {
        name: name.trim(),
        cooked_grams: cookedGrams,
        servings: recipeServings,
        item_yield: itemLabel.trim()
          ? { label: itemLabel.trim(), count: itemCount }
          : null,
        import_source: importSource,
        ingredients: ingredients.map((item) => ({
          food_id: item.food_id,
          portion_id: '1g',
          quantity: ingredientGrams(item),
          source: item.source || null,
        })),
      };
      if (id) {
        await api<void>(`/recipes/${encodeURIComponent(id)}`, {
          method: 'PUT',
          ...json({
            ...recipe,
            revise_history: reviseHistory,
            use_ingredient_nutrition: useIngredientNutrition,
            ...(tandoorUpdateId ? { tandoor_update_id: tandoorUpdateId } : {}),
          }),
        });
      } else {
        await api<{ id: string }>('/recipes', {
          method: 'POST',
          ...json(tandoorLink ? { ...recipe, tandoor: tandoorLink } : recipe),
        });
        if (stagingId)
          await api<void>(`/library/staging/${encodeURIComponent(stagingId)}`, {
            method: 'DELETE',
          });
      }
      await goto('/library/recipes');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not save recipe';
    } finally {
      busy = false;
    }
  }
</script>

<svelte:head
  ><title>{id ? 'Edit' : 'Create'} recipe · Macro Tracker</title></svelte:head
>
<main>
  <AppHeader title={id ? 'Edit recipe' : 'Create recipe'} />
  <p><a href="/library/recipes">Back to recipes</a></p>
  {#if ingredients.length || wholeNutrition.length}
    <section class="card" aria-label="Recipe nutrition">
      <h2>Nutrition</h2>
      {#if previewReady}<div class="table-scroll">
          <table class="nutrition">
            <thead
              ><tr
                ><th>Nutrient</th><th>Per 100 g</th><th
                  >Per serving ({display(cookedGrams / recipeServings)} g)</th
                ></tr
              ></thead
            >
            <tbody
              >{#each macros as macro}<tr
                  ><th>{macro.label}</th>
                  <td
                    >{display(
                      previewReady
                        ? forPortion(previewNutrition, macro.key, 100)
                        : undefined,
                    )}
                    {macro.unit}</td
                  >
                  <td
                    >{display(
                      previewReady
                        ? forPortion(
                            previewNutrition,
                            macro.key,
                            cookedGrams / recipeServings,
                          )
                        : undefined,
                    )}
                    {macro.unit}</td
                  ></tr
                >{/each}</tbody
            >
          </table>
        </div>{/if}
      {#if !previewReady}<p>
          Match every ingredient and enter a valid yield to calculate nutrition.
          Ingredient nutrition may still be loading.
        </p>{/if}
      {#if nutritionIssues.length}
        <div class="nutrition-warning" role="alert">
          <strong
            >Cannot calculate recipe nutrition: required macros are missing</strong
          >
          {#if nutritionBasis === 'exported' && !useIngredientNutrition}
            <p>
              Exported recipe totals are still used. The following issues
              prevent complete ingredient-calculated totals:
            </p>
          {:else}<p>
              Calories, protein, carbs and fat must be reported for every
              ingredient. Check:
            </p>{/if}
          <ul>
            {#each nutritionIssues as issue}<li>
                <strong>{issue.name}:</strong>
                {issue.message}
              </li>{/each}
          </ul>
          <p>Expand the ingredient below to replace its catalogue match.</p>
        </div>
      {/if}
      <p>
        Missing fibre and sugars are assumed to be 0 in calculated recipe
        totals. Calories, protein, carbs and fat are never assumed to be 0.
      </p>
    </section>
  {/if}
  {#if !id}<button
      type="button"
      class="recipe-describe"
      onclick={describeIngredients}>Describe ingredients with AI</button
    >{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if !id}<form class="card" onsubmit={importUrl}>
      <label
        >Import recipe URL (HTTPS) <input
          type="url"
          required
          bind:value={url}
          placeholder="https://example.com/recipe"
        /></label
      >
      <button type="submit" class="quiet" disabled={busy}
        >{busy ? 'Reading…' : 'Read recipe'}</button
      >
      <p>
        Structured recipe data is used first. AI is only used if the page has no
        usable recipe data. Nothing is saved yet.
      </p>
    </form>
    <section class="card">
      <label
        >Or photograph a cookbook recipe page (JPEG, PNG or WebP)
        <input
          type="file"
          accept="image/jpeg,image/png,image/webp"
          capture="environment"
          onchange={importPhoto}
          disabled={busy}
        />
      </label>
      <p>
        AI extracts an editable draft. Check the matches and weigh the
        ingredients; no recipe is saved until you submit below.
      </p>
    </section>
    {#if tandoorConnected}
      <section class="card" aria-label="Import from Tandoor">
        <form
          onsubmit={(event) => {
            event.preventDefault();
            void importFromTandoor(tandoorReference);
          }}
        >
          <label
            >Tandoor recipe link or ID <input
              required
              bind:value={tandoorReference}
              placeholder="https://recipes.example.com/recipe/42"
            /></label
          >
          <button type="submit" class="quiet" disabled={busy}
            >Import from Tandoor</button
          >
        </form>
        <form onsubmit={findTandoorRecipes}>
          <label
            >Or search your Tandoor <input
              type="search"
              bind:value={tandoorQuery}
            /></label
          >
          <button type="submit" class="quiet" disabled={busy}
            >Search Tandoor</button
          >
        </form>
        {#if tandoorResults}
          {#if tandoorResults.length}<ul class="tandoor-results">
              {#each tandoorResults as found (found.id)}<li>
                  {#if found.linked_food_id}{found.name} ·
                    <a
                      href={`/recipe?edit=${encodeURIComponent(found.linked_food_id)}`}
                      >already imported</a
                    >
                  {:else}<button
                      type="button"
                      class="quiet"
                      disabled={busy}
                      onclick={() => importFromTandoor(String(found.id))}
                      >{found.name}</button
                    >{/if}
                </li>{/each}
            </ul>
          {:else}<p>No Tandoor recipes match.</p>{/if}
        {/if}
        <p>
          Ingredients keep the units recorded in Tandoor. Nothing is saved until
          you submit below.
        </p>
      </section>
    {/if}{/if}
  {#if importNotice}<p role="status" style="white-space: pre-wrap">
      {importNotice}
    </p>{/if}
  {#if importSource}
    <section class="card" aria-label="Original recipe source">
      <h2>Original recipe source</h2>
      {#if importSource.kind === 'url'}
        <p>
          Imported from
          {#if importSource.url.startsWith('https://')}<a
              href={importSource.url}
              target="_blank"
              rel="noopener noreferrer">{importSource.url}</a
            >
          {:else}{importSource.url}{/if}
        </p>
      {:else}
        <p>Imported from this cookbook photo:</p>
        {#if /^data:image\/(?:jpeg|png|webp);base64,/.test(importSource.image)}
          <img
            class="source-photo"
            src={importSource.image}
            alt="Original cookbook recipe page"
          />
        {:else}<p>The saved source photo has an unsupported format.</p>{/if}
      {/if}
    </section>
  {/if}
  {#if id}
    <form
      class="card"
      onsubmit={saveReferenceUrl}
      aria-label="Recipe reference URL"
    >
      <h2>Recipe URL</h2>
      <label
        >Reference URL (HTTPS) <input
          type="url"
          pattern="https://.*"
          maxlength="2048"
          bind:value={referenceUrl}
          placeholder="https://example.com/recipe"
        /></label
      >
      <p>
        Add or change a source link without importing ingredients or changing
        nutrition. Leave blank to remove it. Any original import URL or cookbook
        photo is kept.
      </p>
      {#if savedReferenceUrl.startsWith('https://')}<p>
          <a href={savedReferenceUrl} target="_blank" rel="noopener noreferrer"
            >Open saved recipe URL</a
          >
        </p>{/if}
      <button type="submit" disabled={referenceBusy}
        >{referenceBusy ? 'Saving…' : 'Save recipe URL'}</button
      >
      {#if referenceNotice}<p role="status">{referenceNotice}</p>{/if}
    </form>
  {/if}
  <form onsubmit={save}>
    <section class="card">
      <label>Recipe name <input required bind:value={name} /></label>
      <label
        >Cooked yield (g) <input
          required
          type="number"
          min="0.01"
          step="any"
          bind:value={cookedGrams}
          oninput={() => (yieldEdited = true)}
        /></label
      >
      <p>
        Defaults to the sum of ingredient weights; adjust for cooking losses or
        gains.
      </p>
      <label
        >Item label (optional, e.g. taco) <input
          bind:value={itemLabel}
          placeholder="taco"
        /></label
      >
      {#if itemLabel.trim()}
        <label
          >Number of items made <input
            required
            type="number"
            min="0.01"
            step="any"
            bind:value={itemCount}
          /></label
        >
        <label
          >Items per serving <input
            required
            type="number"
            min="0.01"
            step="any"
            bind:value={itemsPerServing}
          /></label
        >
        <p>
          Makes {display(recipeServings)} servings. Log by {itemLabel.trim()},
          full serving, or grams.
        </p>
      {:else}
        <label
          >Number of servings <input
            required
            type="number"
            min="0.01"
            step="any"
            bind:value={servings}
          /></label
        >
      {/if}
    </section>
    {#if exportNotes}<section class="card">
        <h2>Original MacroFactor recipe</h2>
        <p>
          Original exported ingredient text is preserved below (instructions are
          not imported). Ingredient matches may have been reconstructed
          automatically; check their identities and amounts.
        </p>
        {#if nutritionBasis === 'exported'}
          <p>
            Exported nutrition is authoritative. Saving ingredient corrections
            alone does not replace it.
          </p>
          <label
            ><input type="checkbox" bind:checked={useIngredientNutrition} /> Switch
            to ingredient-calculated nutrition when saving</label
          >
        {:else}<p>Nutrition is calculated from ingredients.</p>{/if}
        <pre style="white-space: pre-wrap">{exportNotes}</pre>
      </section>{/if}
    <section class="card">
      <h2>Ingredients</h2>
      <label
        ><input
          type="checkbox"
          checked={ingredients.every((item) => item.showNutrition)}
          onchange={(event) =>
            (ingredients = ingredients.map((item) => ({
              ...item,
              showNutrition: event.currentTarget.checked,
            })))}
        /> Show all ingredient nutrition</label
      >
      {#each ingredients as ingredient, index (index)}
        <details class="ingredient-card" class:alternate={index % 2 === 1}>
          <summary>
            <span class="ingredient-heading"
              >{ingredient.name ||
                ingredient.text ||
                'Unmatched ingredient'}</span
            >
            <span class="ingredient-amount"
              >Added: {ingredientAmount(ingredient)}</span
            >
            {#if ingredient.source}
              <span class="ingredient-source"
                >Source: {ingredient.source.text}{ingredient.source.grams !==
                null
                  ? ` · ${display(ingredient.source.grams)} g originally`
                  : ''}</span
              >
            {/if}
            <span class="ingredient-macros">
              {#each macros.slice(0, 4) as macro}
                <span
                  >{macro.label}: {display(
                    forPortion(
                      nutrition[ingredient.food_id] || [],
                      macro.key,
                      ingredientGrams(ingredient),
                    ),
                  )}
                  {macro.unit}</span
                >
              {/each}
            </span>
          </summary>
          <div class="ingredient-editor">
            {#if ingredient.source}<p>
                Original ingredient: {ingredient.source.text}{ingredient.source
                  .grams !== null
                  ? ` · ${display(ingredient.source.grams)} g originally`
                  : ''}
              </p>
            {:else if ingredient.text}<p>From recipe: {ingredient.text}</p>{/if}
            <strong
              >{ingredient.name || 'No catalogue match — search below'}</strong
            >
            {#if ingredient.food_id}<LastUsed
                foodId={ingredient.food_id}
              />{/if}
            {#if ingredient.brand}<span class="ingredient-brand"
                >{ingredient.brand}</span
              >{/if}
            <label
              ><input type="checkbox" bind:checked={ingredient.showNutrition} />
              Show nutrition for {ingredient.name || 'this ingredient'}</label
            >
            {#if ingredient.showNutrition && ingredient.food_id}
              {#if nutrition[ingredient.food_id]}
                <table class="nutrition">
                  <thead
                    ><tr
                      ><th>Nutrient</th><th>Per 100 g</th><th
                        >For {display(ingredientGrams(ingredient))} g</th
                      ></tr
                    ></thead
                  >
                  <tbody
                    >{#each macros as macro}
                      <tr
                        ><th>{macro.label}</th>
                        <td
                          >{display(
                            forPortion(
                              nutrition[ingredient.food_id],
                              macro.key,
                              100,
                            ),
                          )}
                          {macro.unit}</td
                        >
                        <td
                          >{display(
                            forPortion(
                              nutrition[ingredient.food_id],
                              macro.key,
                              ingredientGrams(ingredient),
                            ),
                          )}
                          {macro.unit}</td
                        ></tr
                      >
                    {/each}</tbody
                  >
                </table>
                <details>
                  <summary>All reported nutrients</summary>
                  <ul>
                    {#each nutrition[ingredient.food_id] as nutrient}
                      <li>
                        {nutrient.key}: {display(nutrient.amount_per_100g)} per 100
                        g · {display(
                          forPortion(
                            nutrition[ingredient.food_id],
                            nutrient.key,
                            ingredientGrams(ingredient),
                          ),
                        )} for {display(ingredientGrams(ingredient))} g
                      </li>
                    {/each}
                  </ul>
                </details>
              {:else if failedNutrition[ingredient.food_id]}
                <p>Could not load nutrition for {ingredient.name}.</p>
                <button
                  type="button"
                  class="quiet"
                  onclick={() => loadNutrition(ingredient.food_id, true)}
                  >Retry nutrition</button
                >
              {:else}<p>Loading nutrition…</p>{/if}
            {/if}
            {#if ingredient.matches?.length}
              <details>
                <summary>Matched foods</summary>
                {#each ingredient.matches as match (match.id)}
                  <button
                    type="button"
                    aria-pressed={ingredient.food_id === match.id}
                    onclick={() => selectIngredient(index, match)}
                  >
                    {match.name} · {match.brand || match.source}<LastUsed
                      foodId={match.id}
                    />
                  </button>
                {/each}
              </details>
            {/if}
            <FoodSearch
              bind:query={ingredient.lookup}
              bind:results={ingredient.results}
              time={mealTime}
              label="Find a different ingredient"
              onSelect={(food) => selectIngredient(index, food)}
            />
            {#if ingredient.portions.length}
              <PortionPicker
                portions={ingredient.portions}
                group={`recipe-${index}`}
                bind:portionId={ingredient.portionId}
                bind:quantity={ingredient.quantity}
              />
            {:else}<p>Loading portions…</p>{/if}
            {#if missingEquivalent(ingredient)}<p role="status">
                <strong>No equivalent:</strong>
                {ingredient.name} has no portion for {ingredient.measure
                  ?.quantity}
                {ingredient.measure?.label}. Enter the weight, or find an
                equivalent below.
              </p>{/if}
            {#if ingredient.portionReference}<PortionReference
                reference={ingredient.portionReference}
              />{/if}
            {#if ingredient.food_id}
              {#key ingredient.food_id}
                <IngredientCopy
                  foodId={ingredient.food_id}
                  foodName={ingredient.name}
                  existingReference={ingredient.portionReference}
                  existingPortions={ingredient.portions}
                  requestedMeasure={selectedMeasure(
                    ingredient.portions,
                    ingredient.portionId,
                    ingredient.quantity,
                  ) ??
                    (missingEquivalent(ingredient)
                      ? (ingredient.measure ?? undefined)
                      : undefined)}
                  onCreated={(food, selection) => {
                    const grams = ingredientGrams(ingredient);
                    ingredient.food_id = food.id;
                    ingredient.name = food.name;
                    ingredient.brand = food.brand;
                    ingredient.portions = food.portions;
                    ingredient.portionReference = food.portion_reference;
                    const portion = food.portions[0];
                    ingredient.portionId = selection?.portionId ?? portion.id;
                    ingredient.quantity =
                      selection?.quantity ?? grams / portion.grams;
                  }}
                />
              {/key}
            {/if}
            <EditDeleteAction
              kind="delete"
              ariaLabel={`Remove ${ingredient.name} from recipe`}
              onclick={() =>
                (ingredients = ingredients.filter((_, i) => i !== index))}
            />
          </div>
        </details>
      {/each}
      <label
        >Meal time for ingredient defaults <input
          type="time"
          bind:value={mealTime}
        /></label
      >
      <small
        >New ingredients use your latest amount near this time; existing amounts
        are unchanged.</small
      >
      <FoodSearch
        bind:query
        bind:results
        time={mealTime}
        onSelect={(food) => {
          clearScanMessages();
          add(food);
        }}
        onInput={() => (scannedBarcode = '')}
        barcode={!!scannedBarcode}
      />
      {#if scanning}
        <BarcodeScanner onScan={addScanned} />
        <button type="button" class="quiet" onclick={() => (scanning = false)}
          >Close scanner</button
        >
      {:else}
        <button type="button" onclick={startScan}>Scan barcode</button>
      {/if}
      {#if scanNotice}<p role="status">{scanNotice}</p>{/if}
      {#if scanError}<p class="error" role="alert">{scanError}</p>{/if}
      {#if missingBarcode}
        <p role="status">
          No food matches barcode {missingBarcode}.
          <a
            href={`/custom-food?barcode=${encodeURIComponent(missingBarcode)}`}
            target="_blank"
            rel="noopener">Create a custom food for it</a
          > in a new tab, keeping this recipe, then scan it again.
        </p>
      {/if}
    </section>
    {#if id}<section class="card">
        <p>
          <strong>History warning:</strong> editing a recipe normally affects only
          future logs. Recalculating past entries also updates historical expenditure
          estimates. Prior servings use the revised yield; direct gram logs stay unchanged.
        </p>
        <label
          ><input type="checkbox" bind:checked={reviseHistory} /> Edit prior entries</label
        >
      </section>{/if}
    <button
      class="action"
      type="submit"
      disabled={busy ||
        !ingredients.length ||
        ingredients.some(
          (item) =>
            !item.food_id ||
            !item.portions.some((p) => p.id === item.portionId) ||
            !Number.isFinite(ingredientGrams(item)) ||
            ingredientGrams(item) <= 0,
        )}>{tandoorUpdateId ? 'Approve Tandoor update' : 'Save recipe'}</button
    >
  </form>
</main>

<style>
  .recipe-describe {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 3rem;
    padding: 0.75rem 1.5rem;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 0.95rem;
    font-weight: 600;
    text-decoration: none;
  }
  .recipe-describe:hover,
  .recipe-describe:focus-visible {
    background: var(--accent-hover);
  }
  .ingredient-card {
    border: 1px solid var(--hairline);
    border-radius: var(--radius);
    padding: 0;
    margin: 0.75rem 0;
    background: var(--surface);
    box-shadow: var(--shadow-sm);
  }
  .ingredient-card.alternate {
    background: var(--surface-2);
  }
  .ingredient-card > summary {
    padding: 1rem;
    cursor: pointer;
  }
  .ingredient-heading {
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .ingredient-amount {
    display: block;
    margin-top: 0.35rem;
    color: var(--ink-soft);
  }
  .ingredient-macros {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 1rem;
    margin-top: 0.5rem;
    font-size: 0.85rem;
  }
  .ingredient-editor {
    padding: 1rem;
    border-top: 1px solid var(--hairline);
  }
  .nutrition-warning {
    border-left: 3px solid var(--warning);
    border-radius: var(--radius-sm);
    padding: 1rem;
    margin-top: 1rem;
    background: var(--warning-soft);
  }
  .nutrition-warning p:last-child,
  .nutrition-warning ul {
    margin-bottom: 0;
  }
  .source-photo {
    display: block;
    width: 100%;
    height: auto;
    max-height: 32rem;
    object-fit: contain;
  }
  .ingredient-source {
    display: block;
    margin-top: 0.35rem;
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
  .ingredient-brand {
    display: block;
    font-style: italic;
    color: var(--ink-soft);
  }
</style>
