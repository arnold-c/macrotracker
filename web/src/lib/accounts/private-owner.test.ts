import { afterEach, expect, it, vi } from 'vitest';

function storage() {
  const values = new Map<string, string>();
  vi.stubGlobal('sessionStorage', {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => {
      values.set(key, value);
    },
    clear: () => values.clear(),
  });
  return values;
}
afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
});
it('clears legacy drafts before first authentication and preserves same-owner drafts on refresh', async () => {
  const values = storage();
  values.set('recipe-draft', 'private legacy draft');
  const { preparePrivateOwner, privateOwner } = await import('./private-owner');
  const cleanup = vi.fn().mockResolvedValue(undefined);
  expect(await preparePrivateOwner('alice', cleanup)).toBe('ready');
  expect(values.has('recipe-draft')).toBe(false);
  expect(cleanup).toHaveBeenCalledTimes(1);
  values.set('diary-queue', 'alice queue');
  expect(await preparePrivateOwner('alice', cleanup)).toBe('ready');
  expect(values.get('diary-queue')).toBe('alice queue');
  expect(cleanup).toHaveBeenCalledTimes(1);
  expect(privateOwner()).toBe('alice');
});
it('requires a reload on account changes and cleans late old-page writes again after reload', async () => {
  const values = storage();
  const { preparePrivateOwner } = await import('./private-owner');
  const cleanup = vi.fn().mockResolvedValue(undefined);
  await preparePrivateOwner('alice', cleanup);
  values.set('recipe-draft', 'alice draft');
  expect(await preparePrivateOwner('bob', cleanup)).toBe('reload');
  expect(values.has('recipe-draft')).toBe(false);
  expect(JSON.parse(values.get('tracker-private-owner')!).ready).toBe(false);
  expect(await preparePrivateOwner('bob', cleanup)).toBe('reload'); // Still the old page.
  values.set('recipe-draft', 'late alice draft');
  vi.resetModules(); // Simulate the actual full-page reload.
  const reloaded = await import('./private-owner');
  expect(await reloaded.preparePrivateOwner('bob', cleanup)).toBe('ready');
  expect(values.has('recipe-draft')).toBe(false);
  expect(JSON.parse(values.get('tracker-private-owner')!).ready).toBe(true);
});
it('never publishes identity from a stale session response after asynchronous cleanup', async () => {
  const values = storage();
  const { preparePrivateOwner, privateOwner } = await import('./private-owner');
  let current = true;
  let finish!: () => void;
  const waiting = preparePrivateOwner(
    'stale',
    () =>
      new Promise<void>((resolve) => {
        finish = resolve;
      }),
    () => current,
  );
  current = false;
  finish();
  expect(await waiting).toBe('stale');
  expect(privateOwner()).toBeNull();
  expect(values.has('tracker-private-owner')).toBe(false);
});
