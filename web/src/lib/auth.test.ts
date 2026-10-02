import { afterEach, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';
import {
  authentication,
  refreshSession,
  signIn,
  signOut,
  changePassword,
  passwordError,
  changeUsername,
  usernameError,
} from './auth';

const account = {
  user_id: 'legacy',
  username: 'username',
  is_admin: true,
  must_change_password: false,
};
const ok = (body: unknown) =>
  new Response(JSON.stringify(body), { status: 200 });
afterEach(() => {
  vi.unstubAllGlobals();
  authentication.set({ ready: false, account: null, error: '' });
});

it('checks the cookie session without caching or exposing a token to JavaScript', async () => {
  const fetch = vi.fn().mockResolvedValue(ok(account));
  vi.stubGlobal('fetch', fetch);
  await refreshSession();
  expect(fetch).toHaveBeenCalledWith(
    '/api/v1/auth/session',
    expect.objectContaining({
      credentials: 'same-origin',
      cache: 'no-store',
      method: 'GET',
    }),
  );
  expect(get(authentication)).toEqual({ ready: true, account, error: '' });
});

it('distinguishes signed-out status from a connection failure and allows retry', async () => {
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(new Response('', { status: 401 }))
    .mockRejectedValueOnce(new Error('offline'))
    .mockResolvedValueOnce(ok(account));
  vi.stubGlobal('fetch', fetch);
  await refreshSession();
  expect(get(authentication)).toEqual({
    ready: true,
    account: null,
    error: '',
  });
  await refreshSession();
  expect(get(authentication).error).toContain('Could not check');
  await refreshSession();
  expect(get(authentication)).toEqual({ ready: true, account, error: '' });
});

it('ignores an old session check that finishes after a newer sign-in', async () => {
  let finish!: (response: Response) => void;
  const pending = new Promise<Response>((resolve) => (finish = resolve));
  vi.stubGlobal(
    'fetch',
    vi.fn().mockReturnValueOnce(pending).mockResolvedValueOnce(ok(account)),
  );
  const checking = refreshSession();
  await signIn('username', 'a test password');
  finish(new Response('', { status: 401 }));
  await checking;
  expect(get(authentication).account).toEqual(account);
});

it('defers a focus check until an in-flight credential response has set its cookie', async () => {
  let finish!: (response: Response) => void;
  const pending = new Promise<Response>((resolve) => (finish = resolve));
  const fetch = vi
    .fn()
    .mockReturnValueOnce(pending)
    .mockResolvedValueOnce(ok(account));
  vi.stubGlobal('fetch', fetch);
  const signingIn = signIn('username', 'temporary password');
  await refreshSession();
  expect(fetch).toHaveBeenCalledTimes(1);
  finish(ok(account));
  await signingIn;
  await vi.waitFor(() => expect(fetch).toHaveBeenCalledTimes(2));
  expect(get(authentication).account).toEqual(account);
});

it('does not let a session check finishing after logout reopen private pages', async () => {
  let finishLogout!: (response: Response) => void;
  let finishCheck!: (response: Response) => void;
  vi.stubGlobal(
    'fetch',
    vi
      .fn()
      .mockReturnValueOnce(
        new Promise<Response>((resolve) => (finishLogout = resolve)),
      )
      .mockReturnValueOnce(
        new Promise<Response>((resolve) => (finishCheck = resolve)),
      ),
  );
  authentication.set({ ready: true, account, error: '' });
  const signingOut = signOut();
  const checking = refreshSession();
  finishLogout(new Response(null, { status: 204 }));
  await signingOut;
  finishCheck(ok(account));
  await checking;
  expect(get(authentication).account).toBeNull();
});

it('keeps a temporary account gated until its password is successfully changed', async () => {
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(ok({ ...account, must_change_password: true }))
    .mockResolvedValueOnce(ok(account));
  vi.stubGlobal('fetch', fetch);
  await signIn('username', 'temporary password');
  expect(get(authentication).account?.must_change_password).toBe(true);
  await changePassword('temporary password', 'new password long enough');
  expect(fetch).toHaveBeenLastCalledWith(
    '/api/v1/auth/password',
    expect.objectContaining({
      method: 'POST',
      credentials: 'same-origin',
      body: JSON.stringify({
        current_password: 'temporary password',
        new_password: 'new password long enough',
      }),
    }),
  );
  expect(get(authentication).account?.must_change_password).toBe(false);
});

it('reports server credential errors without creating a signed-in account', async () => {
  vi.stubGlobal(
    'fetch',
    vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify({
          code: 'invalid_credentials',
          message: 'Incorrect username or password.',
        }),
        { status: 401 },
      ),
    ),
  );
  await expect(signIn('username', 'wrong')).rejects.toMatchObject({
    status: 401,
    message: 'Incorrect username or password.',
  });
  expect(get(authentication).account).toBeNull();
});

it('signs out locally after server revocation or an already expired session', async () => {
  vi.stubGlobal(
    'fetch',
    vi
      .fn()
      .mockResolvedValueOnce(new Response(null, { status: 204 }))
      .mockResolvedValueOnce(new Response('', { status: 401 })),
  );
  for (let i = 0; i < 2; i++) {
    authentication.set({ ready: true, account, error: '' });
    await signOut();
    expect(get(authentication).account).toBeNull();
  }
});

it('does not claim logout succeeded if the server could not revoke the cookie', async () => {
  authentication.set({ ready: true, account, error: '' });
  vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new Error('offline')));
  await expect(signOut()).rejects.toThrow('offline');
  expect(get(authentication).account).toEqual(account);
});

it('renames the signed-in account without changing its identity or permissions', async () => {
  authentication.set({ ready: true, account, error: '' });
  const fetch = vi
    .fn()
    .mockResolvedValue(ok({ ...account, username: 'New.name-123' }));
  vi.stubGlobal('fetch', fetch);
  await changeUsername('current test password', 'New.name-123');
  expect(fetch).toHaveBeenCalledWith(
    '/api/v1/auth/username',
    expect.objectContaining({
      method: 'POST',
      credentials: 'same-origin',
      cache: 'no-store',
      body: JSON.stringify({
        current_password: 'current test password',
        new_username: 'New.name-123',
      }),
    }),
  );
  expect(get(authentication).account).toEqual({
    ...account,
    username: 'New.name-123',
  });
});

it('keeps the current name and account on a failed username change', async () => {
  authentication.set({ ready: true, account, error: '' });
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(
      new Response(
        JSON.stringify({ message: 'That username is already in use.' }),
        { status: 409 },
      ),
    )
    .mockResolvedValueOnce(
      new Response(
        JSON.stringify({ message: 'Incorrect username or password.' }),
        { status: 401 },
      ),
    );
  vi.stubGlobal('fetch', fetch);
  for (const status of [409, 401]) {
    await expect(
      changeUsername('test password', 'taken'),
    ).rejects.toMatchObject({ status });
    expect(get(authentication).account).toEqual(account);
  }
});

it('validates username syntax and length without silently trimming or changing case', () => {
  for (const name of ['a', 'Name_123.test-user', 'a'.repeat(64)])
    expect(usernameError(name)).toBeNull();
  for (const name of [
    '',
    ' has-space',
    'has space',
    'trailing ',
    'name\n',
    'é',
    'name@example',
    'user/name',
    'a'.repeat(65),
  ]) {
    expect(usernameError(name)).toContain('1–64');
  }
});

it('validates password length, Unicode byte limits and confirmation without trimming', () => {
  expect(passwordError('short', 'short')).toContain('12');
  expect(passwordError('            ', '            ')).toContain('12');
  expect(passwordError('a secure new password', 'different')).toContain(
    'match',
  );
  expect(
    passwordError('a secure new password', 'a secure new password'),
  ).toBeNull();
  expect(passwordError('😀'.repeat(300), '😀'.repeat(300))).toContain('1024');
  expect(
    passwordError(' leading space password ', ' leading space password '),
  ).toBeNull();
});
