import { expect, it } from 'vitest';
import { CHANGE_SERVER_URL, canChangeServer } from './native-shell';

it('offers Change server only when the app shell advertises it', () => {
  expect(canChangeServer({})).toBe(false);
  expect(canChangeServer({ __TRACKER_NATIVE__: { barcode: true } })).toBe(
    false,
  );
  expect(
    canChangeServer({ __TRACKER_NATIVE__: { changeServer: true } }),
  ).toBe(true);
});

it('uses a reserved host that never resolves', () => {
  // The shell matches this host (apps/tauri/src/lib.rs).
  expect(new URL(CHANGE_SERVER_URL).hostname).toBe('change-server.invalid');
});
