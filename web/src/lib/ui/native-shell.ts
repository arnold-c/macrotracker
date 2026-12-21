// What the Tauri app shell offers to the server's pages (ADR 0011,
// ADR 0013). The shell sets `__TRACKER_NATIVE__` before each page loads
// and, with `withGlobalTauri`, exposes `__TAURI__.core.invoke`. Browsers
// have neither.

export type Invoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>;

export interface NativeShell {
  __TRACKER_NATIVE__?: { barcode?: boolean; changeServer?: boolean };
  __TAURI__?: { core?: { invoke?: Invoke } };
}

export const currentShell = (): NativeShell =>
  globalThis as unknown as NativeShell;

/** Navigating here makes the app reopen its setup page to choose another
 * server: the shell intercepts it (apps/tauri/src/lib.rs). `.invalid`
 * never resolves, so nothing is requested if it is not intercepted. */
export const CHANGE_SERVER_URL = 'https://change-server.invalid/';

export const canChangeServer = (shell: NativeShell = currentShell()) =>
  shell.__TRACKER_NATIVE__?.changeServer === true;
