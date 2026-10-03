import { json } from '../api';
import { writable } from 'svelte/store';
import { ApiError } from '../api';
import { preparePrivateOwner } from './private-owner';
import { clearRecipePhotos } from '../recipes/recipe-photo-draft';

export interface Account {
  user_id: string;
  username: string;
  is_admin: boolean;
  must_change_password: boolean;
}
export interface ManagedAccount extends Account {
  disabled: boolean;
}
interface Authentication {
  ready: boolean;
  account: Account | null;
  error: string;
}
export const authentication = writable<Authentication>({
  ready: false,
  account: null,
  error: '',
});
let generation = 0;
let credentialRequests = 0;
let refreshPending = false;
const sessionEventKey = 'tracker-session-changed';

async function request<T>(path: string, body?: unknown): Promise<T> {
  const response = await fetch(`/api/v1/auth/${path}`, {
    method: body === undefined ? 'GET' : 'POST',
    credentials: 'same-origin',
    cache: 'no-store',
    ...(body === undefined
      ? {}
      : {
          ...json(body),
        }),
  });
  if (!response.ok) {
    let details: unknown = null;
    try {
      details = await response.json();
    } catch {
      /* Retain the status on plain errors. */
    }
    throw new ApiError(response.status, details);
  }
  return response.status === 204
    ? (undefined as T)
    : (response.json() as Promise<T>);
}
async function acceptOwner(owner: string, attempt: number): Promise<boolean> {
  if (typeof window === 'undefined') return attempt === generation;
  const result = await preparePrivateOwner(
    owner,
    clearRecipePhotos,
    () => attempt === generation,
  );
  if (result === 'reload') {
    window.location.replace('/');
    return false;
  }
  return result === 'ready' && attempt === generation;
}
function broadcast() {
  try {
    localStorage.setItem(sessionEventKey, crypto.randomUUID());
  } catch {
    /* Cookies work without local storage. */
  }
}
export async function refreshSession(): Promise<void> {
  // A focus check must not race a login/password response that sets a cookie.
  if (credentialRequests) {
    refreshPending = true;
    return;
  }
  const attempt = ++generation;
  try {
    const account = await request<Account>('session');
    if (
      attempt === generation &&
      (await acceptOwner(account.user_id, attempt))
    ) {
      authentication.set({ ready: true, account, error: '' });
    }
  } catch (error) {
    if (attempt !== generation) return;
    if (error instanceof ApiError && error.status === 401) {
      authentication.set({ ready: true, account: null, error: '' });
    } else {
      authentication.update((state) => ({
        ...state,
        ready: true,
        error: 'Could not check your session. Try again.',
      }));
    }
  }
}
async function updateAccount(path: string, body: unknown): Promise<void> {
  const attempt = ++generation;
  credentialRequests++;
  try {
    const account = await request<Account>(path, body);
    broadcast(); // Cookie changes must notify other tabs even if this tab reloads.
    if (attempt !== generation) {
      refreshPending = true;
      return;
    }
    if (!(await acceptOwner(account.user_id, attempt))) return;
    authentication.set({ ready: true, account, error: '' });
  } finally {
    credentialRequests--;
    if (!credentialRequests && refreshPending) {
      refreshPending = false;
      void refreshSession();
    }
  }
}
export function signIn(username: string, password: string): Promise<void> {
  return updateAccount('login', { username, password });
}
export function usernameError(username: string): string | null {
  return username.length >= 1 &&
    username.length <= 64 &&
    !/[^A-Za-z0-9_.-]/.test(username)
    ? null
    : 'Use 1–64 ASCII letters, numbers, dots, underscores or hyphens.';
}
export function changeUsername(
  currentPassword: string,
  newUsername: string,
): Promise<void> {
  return updateAccount('username', {
    current_password: currentPassword,
    new_username: newUsername,
  });
}
export function passwordError(
  password: string,
  confirmation: string,
): string | null {
  if (
    [...password].length < 12 ||
    new TextEncoder().encode(password).length > 1024 ||
    !password.trim()
  ) {
    return 'Use at least 12 characters and at most 1024 bytes.';
  }
  return password === confirmation ? null : 'The new passwords do not match.';
}
export function changePassword(
  currentPassword: string,
  newPassword: string,
): Promise<void> {
  return updateAccount('password', {
    current_password: currentPassword,
    new_password: newPassword,
  });
}
export async function signOut(): Promise<void> {
  ++generation;
  try {
    await request('logout', {});
  } catch (error) {
    if (!(error instanceof ApiError && error.status === 401)) throw error;
  }
  ++generation; // Discard any focus check started while logout was pending.
  authentication.set({ ready: true, account: null, error: '' });
  broadcast();
}

/** Private pages are unmounted immediately, then cookie state is rechecked. */
export function watchAuthentication(): () => void {
  const required = () => {
    ++generation;
    authentication.update((state) => ({
      ...state,
      account: null,
      ready: false,
    }));
    void refreshSession();
  };
  const visible = () => {
    if (document.visibilityState === 'visible') void refreshSession();
  };
  const changed = (event: StorageEvent) => {
    if (event.key === sessionEventKey) required();
  };
  window.addEventListener('tracker-auth-required', required);
  window.addEventListener('storage', changed);
  document.addEventListener('visibilitychange', visible);
  return () => {
    window.removeEventListener('tracker-auth-required', required);
    window.removeEventListener('storage', changed);
    document.removeEventListener('visibilitychange', visible);
    ++generation;
  };
}
