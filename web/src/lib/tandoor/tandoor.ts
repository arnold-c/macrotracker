import { api, json } from '../api';

/** The signed-in user's Tandoor connection; the token is never returned. */
export interface TandoorStatus {
  available: boolean;
  connected: boolean;
  base_url: string | null;
  watch: boolean;
  checked_at: string | null;
  check_error: string;
}

export interface TandoorConnectionInput {
  base_url: string;
  /** Omit to keep the saved token. */
  token?: string;
  watch: boolean;
}

export function tandoorStatus(): Promise<TandoorStatus> {
  return api<TandoorStatus>('/tandoor/connection');
}

export function connectTandoor(
  input: TandoorConnectionInput,
): Promise<TandoorStatus> {
  return api<TandoorStatus>('/tandoor/connection', {
    method: 'PUT',
    ...json(input),
  });
}

export function disconnectTandoor(): Promise<void> {
  return api<void>('/tandoor/connection', { method: 'DELETE' });
}

/** Saved with a new recipe to link it to the imported Tandoor version. */
export interface TandoorLink {
  recipe_id: number;
  fingerprint: string;
}

export interface TandoorFound {
  id: number;
  name: string;
  /** The Library recipe already imported from it, if any. */
  linked_food_id: string | null;
}

export function searchTandoor(query: string): Promise<TandoorFound[]> {
  return api<TandoorFound[]>(
    `/tandoor/recipes?query=${encodeURIComponent(query.trim())}`,
  );
}

/** A recipe-import proposal plus its Tandoor link and recipe page. */
export function importTandoor<P>(
  recipe: string,
): Promise<P & { tandoor: TandoorLink; url: string }> {
  return api('/tandoor/import', {
    method: 'POST',
    ...json({ recipe: recipe.trim() }),
  });
}

export type TandoorLinkState = 'current' | 'changed' | 'removed';

/** A Library recipe imported from Tandoor, with its last check result. */
export interface TandoorLinked {
  food_id: string;
  name: string;
  tandoor_id: number;
  state: TandoorLinkState;
  checked_at: string | null;
  /** A pulled version awaiting review. */
  pending_update: string | null;
}

/** Pull Tandoor's current version of each recipe into review. */
export function pullTandoor(
  foodIds: string[],
  reviseHistory: boolean,
): Promise<TandoorLinked[]> {
  return api<TandoorLinked[]>('/tandoor/pull', {
    method: 'POST',
    ...json({ food_ids: foodIds, revise_history: reviseHistory }),
  });
}

export interface UpdateProposal<I> {
  name: string;
  servings: number;
  ingredients: I[];
  /** Reviewed lines Tandoor no longer has; they are dropped. */
  removed: string[];
  /** Ingredients added in the tracker; they are kept. */
  local: { food_id: string; name: string; grams: number }[];
}

export interface TandoorUpdate<I> {
  id: string;
  food_id: string;
  revise_history: boolean;
  proposal: UpdateProposal<I>;
}

export function tandoorUpdate<I>(id: string): Promise<TandoorUpdate<I>> {
  return api<TandoorUpdate<I>>(`/tandoor/updates/${encodeURIComponent(id)}`);
}

/** Keep the recipe as it is and accept the pulled version as seen. */
export function dismissTandoorUpdate(id: string): Promise<void> {
  return api<void>(`/tandoor/updates/${encodeURIComponent(id)}`, {
    method: 'DELETE',
  });
}

export function reviewLink(foodId: string, updateId: string): string {
  return `/recipe?edit=${encodeURIComponent(foodId)}&tandoorUpdate=${encodeURIComponent(updateId)}`;
}

/** What the review of a pulled update keeps, drops and needs checked. */
export function updateNotice(
  proposal: UpdateProposal<{ reviewed_grams?: number }>,
  cookedGrams: number,
): string {
  const unchanged = proposal.ingredients.filter(
    (item) => item.reviewed_grams != null,
  ).length;
  const changed = proposal.ingredients.length - unchanged;
  return [
    `Reviewing the Tandoor update. ${unchanged} unchanged ${unchanged === 1 ? 'line keeps' : 'lines keep'} your matches and amounts; ${changed} new or changed ${changed === 1 ? 'line needs' : 'lines need'} review.`,
    proposal.removed.length
      ? `Removed in Tandoor: ${proposal.removed.join('; ')}.`
      : '',
    proposal.local.length
      ? `Kept ingredients you added: ${proposal.local.map((item) => item.name).join('; ')}.`
      : '',
    `The cooked yield is still ${Math.round(cookedGrams * 10) / 10} g; adjust it if the ingredients changed.`,
    'The current recipe stays in use until you save.',
  ]
    .filter(Boolean)
    .join('\n');
}

export function tandoorLinks(): Promise<TandoorLinked[]> {
  return api<TandoorLinked[]>('/tandoor/links');
}

/** Check every linked recipe now; returns the updated states. */
export function checkTandoor(): Promise<TandoorLinked[]> {
  return api<TandoorLinked[]>('/tandoor/check', { method: 'POST' });
}

export function setTandoorWatch(watch: boolean): Promise<TandoorStatus> {
  return api<TandoorStatus>('/tandoor/watch', {
    method: 'PUT',
    ...json({ watch }),
  });
}

/** Linked recipes needing attention, changed first. */
export function attentionLinks(links: TandoorLinked[]): TandoorLinked[] {
  const order: Record<TandoorLinkState, number> = {
    changed: 0,
    removed: 1,
    current: 2,
  };
  return links
    .filter((link) => link.state !== 'current')
    .sort((a, b) => order[a.state] - order[b.state]);
}

/** A Tandoor recipe queued by bulk import, waiting for review. */
export interface QueuedImport {
  tandoor_id: number;
  name: string;
}

export interface ImportQueue {
  queued: QueuedImport[];
  skipped: number;
  /** Set by a bulk import: recipes listed in Tandoor, and whether all were. */
  found?: number;
  complete?: boolean;
}

export function tandoorImports(): Promise<ImportQueue> {
  return api<ImportQueue>('/tandoor/imports');
}

/** Queue every Tandoor recipe not yet in the Library; nothing is saved. */
export function bulkImportTandoor(): Promise<ImportQueue> {
  return api<ImportQueue>('/tandoor/bulk-import', { method: 'POST' });
}

export function skipTandoorImport(tandoorId: number): Promise<void> {
  return api<void>(`/tandoor/imports/${tandoorId}/skip`, { method: 'POST' });
}

export function requeueSkippedImports(): Promise<ImportQueue> {
  return api<ImportQueue>('/tandoor/imports/requeue', { method: 'POST' });
}

/** Opens Create recipe and starts the import review for a queued recipe. */
export function queuedImportLink(tandoorId: number): string {
  return `/recipe?tandoorImport=${tandoorId}`;
}

export function bulkImportMessage(queue: ImportQueue): string {
  const count = queue.queued.length;
  return [
    `Found ${queue.found ?? 0} recipes in Tandoor${queue.complete === false ? ' (only the first 5000 were listed)' : ''}.`,
    `${count} ${count === 1 ? 'is' : 'are'} waiting for review in Library → Recipes; recipes already in your Library are not queued.`,
    queue.skipped ? `${queue.skipped} skipped.` : '',
  ]
    .filter(Boolean)
    .join(' ');
}

/** Host names allowed to resolve to private addresses (administrators). */
export interface PrivateHosts {
  hosts: string[];
  /** Set by the server operator's environment; read-only here. */
  environment: string[];
}

export function privateHosts(): Promise<PrivateHosts> {
  return api<PrivateHosts>('/admin/tandoor/private-hosts');
}

export function savePrivateHosts(hosts: string[]): Promise<PrivateHosts> {
  return api<PrivateHosts>('/admin/tandoor/private-hosts', {
    method: 'PUT',
    ...json({ hosts }),
  });
}

/** One host per line; commas and spaces also separate hosts. */
export function hostList(text: string): string[] {
  return text
    .split(/[\s,]+/)
    .map((host) => host.trim())
    .filter(Boolean);
}

/** Blank tokens keep the saved one; a new connection needs a token. */
export function connectionInput(
  baseUrl: string,
  token: string,
  watch: boolean,
): TandoorConnectionInput {
  const trimmed = token.trim();
  return {
    base_url: baseUrl.trim(),
    watch,
    ...(trimmed ? { token: trimmed } : {}),
  };
}
