import { afterEach, expect, it, vi } from 'vitest';
import { api, apiOptional, ApiError } from './api';

afterEach(() => vi.unstubAllGlobals());

it('retains structured failure details and the server message for both API helpers', async () => {
  const details = { message: 'Text parsing did not return a valid food list.', parsing: { task: 'describe', attempts: [] } };
  const fetch = vi.fn(async () => new Response(JSON.stringify(details), { status: 502 }));
  vi.stubGlobal('fetch', fetch);
  for (const request of [() => api('/describe'), () => apiOptional('/describe')]) {
    await expect(request()).rejects.toBeInstanceOf(ApiError);
    await expect(request()).rejects.toMatchObject({ status: 502, message: details.message, details });
  }
});

it('keeps status-based errors when the response body is not structured JSON', async () => {
  vi.stubGlobal('fetch', vi.fn(async () => new Response('Bad Gateway', { status: 502 })));
  await expect(api('/describe')).rejects.toMatchObject({ message: 'Request failed (502)', status: 502, details: null });
});

it('does not hide HTTP failures behind an empty or unrelated JSON message', async () => {
  for (const details of [{ message: ' ' }, { error: 'upstream failure' }, null]) {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify(details), { status: 502 })));
    await expect(api('/describe')).rejects.toMatchObject({ message: 'Request failed (502)', status: 502 });
  }
});

it('preserves optional 404, no-content and ordinary successful responses', async () => {
  const fetch = vi.fn()
    .mockResolvedValueOnce(new Response('', { status: 404 }))
    .mockResolvedValueOnce(new Response(null, { status: 204 }))
    .mockResolvedValueOnce(new Response(JSON.stringify({ ok: true }), { status: 200 }));
  vi.stubGlobal('fetch', fetch);
  expect(await apiOptional('/missing')).toBeNull();
  expect(await api('/deleted')).toBeUndefined();
  expect(await api('/found')).toEqual({ ok: true });
});
