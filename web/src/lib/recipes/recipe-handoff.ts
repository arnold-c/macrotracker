export interface DraftIngredient {
  food_id: string;
  name: string;
  grams: number;
  source?: { text: string; grams: number | null } | null;
}

export interface RecipeDraft<I extends DraftIngredient = DraftIngredient> {
  name: string;
  servings: number;
  cookedGrams: number;
  yieldEdited: boolean;
  ingredients: I[];
  itemLabel?: string;
  itemCount?: number;
  itemsPerServing?: number;
  notice?: string;
  importSource?: { kind: 'url'; url: string } | null;
  photoDraftKey?: string | null;
  original?: unknown;
  stagingId?: string;
  /** Tandoor import link, kept while describing extra ingredients. */
  tandoor?: { recipe_id: number; fingerprint: string } | null;
}

interface DiaryDraft {
  ingredients: DraftIngredient[];
  cookedGrams: number;
}

type Storage = Pick<globalThis.Storage, 'getItem' | 'setItem' | 'removeItem'>;
const keys = {
  draft: 'recipe-draft',
  described: 'recipe-described',
  diary: 'recipe-from-diary',
} as const;

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}
function finite(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value);
}
/** Validate restored shapes, not whether an unfinished amount can be submitted.
 * Nullable legacy defaults and finite zero/negative quantities remain editable.
 * Action validation owns positivity; compatible opaque extras survive. */
function reviewFields(item: Record<string, unknown>): boolean {
  if (item.quantity != null && !finite(item.quantity)) return false;
  if (item.portionId != null && typeof item.portionId !== 'string') return false;
  if (item.showNutrition != null && typeof item.showNutrition !== 'boolean')
    return false;
  const portions = item.portions;
  if (portions != null && (!Array.isArray(portions) || !portions.every((portion) =>
    record(portion) && typeof portion.id === 'string' &&
    typeof portion.name === 'string' && finite(portion.grams) && portion.grams >= 0 &&
    (portion.is_label_serving == null || typeof portion.is_label_serving === 'boolean')
  ))) return false;
  const nutrients = item.nutrients;
  return nutrients == null || (Array.isArray(nutrients) && nutrients.every((nutrient) =>
    record(nutrient) && typeof nutrient.key === 'string' &&
    finite(nutrient.amount_per_100g)
  ));
}

function ingredients(value: unknown): asserts value is DraftIngredient[] {
  if (!Array.isArray(value) || value.some((item) => {
    if (!record(item) || typeof item.food_id !== 'string' ||
        typeof item.name !== 'string' || !finite(item.grams) || item.grams < 0 ||
        !reviewFields(item))
      return true;
    const source = item.source;
    return source != null && (!record(source) || typeof source.text !== 'string' ||
      (source.grams !== null && (!finite(source.grams) || source.grams < 0)));
  })) throw new Error('Invalid recipe ingredient handoff');
}
function draft<I extends DraftIngredient>(value: unknown): RecipeDraft<I> {
  if (!record(value)) throw new Error('Invalid recipe draft');
  for (const key of ['servings', 'cookedGrams', 'itemCount', 'itemsPerServing']) {
    if (value[key] !== undefined && !finite(value[key]))
      throw new Error(`Invalid recipe draft ${key}`);
  }
  for (const key of ['name', 'itemLabel', 'notice', 'stagingId', 'photoDraftKey']) {
    if (value[key] != null && typeof value[key] !== 'string')
      throw new Error(`Invalid recipe draft ${key}`);
  }
  if (value.yieldEdited !== undefined && typeof value.yieldEdited !== 'boolean')
    throw new Error('Invalid recipe yield choice');
  if (value.importSource != null && (!record(value.importSource) ||
      value.importSource.kind !== 'url' || typeof value.importSource.url !== 'string'))
    throw new Error('Invalid recipe import source');
  if (value.tandoor != null && (!record(value.tandoor) ||
      !finite(value.tandoor.recipe_id) || typeof value.tandoor.fingerprint !== 'string'))
    throw new Error('Invalid Tandoor link');
  const rows = value.ingredients ?? [];
  ingredients(rows);
  // Validate shared/restored fields; compatible view-specific extras stay intact.
  return {
    ...value,
    name: (value.name as string | undefined) ?? '',
    servings: (value.servings as number | undefined) ?? 1,
    cookedGrams: (value.cookedGrams as number | undefined) ?? 0,
    yieldEdited: (value.yieldEdited as boolean | undefined) ?? false,
    ingredients: rows as I[],
  };
}

export function readRecipeDraft<I extends DraftIngredient>(
  storage: Storage = sessionStorage,
): RecipeDraft<I> {
  return draft<I>(JSON.parse(storage.getItem(keys.draft) || '{}'));
}
export function writeRecipeDraft<I extends DraftIngredient>(
  value: RecipeDraft<I>, storage: Storage = sessionStorage,
): void {
  draft<I>(value);
  storage.setItem(keys.draft, JSON.stringify(value));
}
export function clearRecipeDraft(storage: Storage = sessionStorage): void {
  storage.removeItem(keys.draft);
}
export function writeDescribedIngredients(
  value: DraftIngredient[], storage: Storage = sessionStorage,
): void {
  ingredients(value);
  storage.setItem(keys.described, JSON.stringify(value));
}

/** Consume both halves once, including malformed handoffs; photos remain in IDB. */
export function consumeRecipeReview<I extends DraftIngredient>(
  storage: Storage = sessionStorage,
): { draft: RecipeDraft<I>; ingredients: I[] } | null {
  const described = storage.getItem(keys.described);
  if (described === null) return null;
  const saved = storage.getItem(keys.draft);
  storage.removeItem(keys.described);
  storage.removeItem(keys.draft);
  const rows: unknown = JSON.parse(described);
  ingredients(rows);
  return { draft: draft<I>(JSON.parse(saved || '{}')), ingredients: rows as I[] };
}
export function writeDiaryRecipe(
  value: DiaryDraft, storage: Storage = sessionStorage,
): void {
  ingredients(value.ingredients);
  if (!finite(value.cookedGrams)) throw new Error('Invalid diary recipe yield');
  storage.setItem(keys.diary, JSON.stringify(value));
}
export function consumeDiaryRecipe(storage: Storage = sessionStorage): DiaryDraft | null {
  const saved = storage.getItem(keys.diary);
  if (saved === null) return null;
  storage.removeItem(keys.diary);
  const value: unknown = JSON.parse(saved);
  // Legacy handoffs were bare ingredient arrays; they had no explicit yield.
  if (Array.isArray(value)) {
    ingredients(value);
    return { ingredients: value, cookedGrams: 0 };
  }
  if (!record(value)) throw new Error('Invalid diary recipe handoff');
  ingredients(value.ingredients);
  if (!finite(value.cookedGrams)) throw new Error('Invalid diary recipe yield');
  return { ingredients: value.ingredients, cookedGrams: value.cookedGrams };
}
