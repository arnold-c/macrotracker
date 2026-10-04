import { afterEach, expect, it, vi } from 'vitest';
import { api, json } from '../api';

afterEach(() => vi.unstubAllGlobals());
const paths = [
  '/import/macrofactor/preview', '/import/macrofactor/confirm',
  '/data/restore/preview', '/data/restore', '/data/reset',
  '/admin/accounts/target/restore/preview', '/admin/accounts/target/restore',
];
it.each(paths)('notifies authentication for expired sessions during %s', async (path) => {
  const dispatchEvent = vi.fn();
  vi.stubGlobal('window', { dispatchEvent });
  vi.stubGlobal('fetch', vi.fn(async () => new Response('', { status: 401 })));
  await expect(api(path, { method: 'POST' })).rejects.toMatchObject({ status: 401 });
  expect(dispatchEvent.mock.calls[0][0].type).toBe('tracker-auth-required');
});
it.each(paths)('notifies required password replacement during %s', async (path) => {
  const dispatchEvent = vi.fn();
  vi.stubGlobal('window', { dispatchEvent });
  const details = { code: 'password_change_required', message: 'Replace your temporary password.' };
  vi.stubGlobal('fetch', vi.fn(async () => Response.json(details, { status: 403 })));
  await expect(api(path, { method: 'POST' })).rejects.toMatchObject({ status: 403, details });
  expect(dispatchEvent.mock.calls[0][0].type).toBe('tracker-auth-required');
});
it('posts multipart previews without a JSON header, retaining cookies and no-store', async () => {
  const fetch = vi.fn(async (_path: string, _init?: RequestInit) => Response.json({ workbook_id: 'staged' }));
  vi.stubGlobal('fetch', fetch);
  const form = new FormData();
  form.append('food_log', 'synthetic');
  expect(await api('/import/macrofactor/preview', { method: 'POST', body: form }))
    .toEqual({ workbook_id: 'staged' });
  expect(fetch.mock.calls[0][1]).toMatchObject({
    method: 'POST', body: form, credentials: 'same-origin', cache: 'no-store',
  });
  expect(fetch.mock.calls[0][1]?.headers).toBeUndefined();
});
it('retains plain-text recovery validation and handles no-content reset success', async () => {
  const fetch = vi.fn()
    .mockResolvedValueOnce(new Response('Original owner required', {
      status: 400, headers: { 'content-type': 'text/plain' },
    }))
    .mockResolvedValueOnce(new Response(null, { status: 204 }));
  vi.stubGlobal('fetch', fetch);
  await expect(api('/data/restore', { method: 'POST', ...json({ confirmation: 'RESTORE' }) }))
    .rejects.toMatchObject({ message: 'Original owner required', status: 400 });
  expect(await api('/data/reset', { method: 'POST', ...json({ confirmation: 'RESET' }) }))
    .toBeUndefined();
});
