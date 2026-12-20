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
