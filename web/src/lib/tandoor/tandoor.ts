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
