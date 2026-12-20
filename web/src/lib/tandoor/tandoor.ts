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
