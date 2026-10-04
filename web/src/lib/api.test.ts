import { afterEach, expect, it, vi } from 'vitest';
import { api, apiOptional, ApiError, deviceTimeZone } from './api';

afterEach(() => vi.unstubAllGlobals());

it('reads the device time zone at use time without changing fallback policy', () => {
  let timeZone = 'America/Toronto';
  vi.stubGlobal('Intl', {
    DateTimeFormat: () => ({ resolvedOptions: () => ({ timeZone }) }),
  });
  expect(deviceTimeZone()).toBe('America/Toronto');
  timeZone = 'Pacific/Auckland';
  expect(deviceTimeZone()).toBe('Pacific/Auckland');
  timeZone = '';
  expect(deviceTimeZone()).toBe('');
});

it('retains structured failure details and the server message for both API helpers', async () => {
  const details = {
    message: 'Text parsing did not return a valid food list.',
    parsing: { task: 'describe', attempts: [] },
  };
  const fetch = vi.fn(
    async () => new Response(JSON.stringify(details), { status: 502 }),
  );
  vi.stubGlobal('fetch', fetch);
  for (const request of [
    () => api('/describe'),
    () => apiOptional('/describe'),
  ]) {
    await expect(request()).rejects.toBeInstanceOf(ApiError);
    await expect(request()).rejects.toMatchObject({
      status: 502,
      message: details.message,
      details,
    });
  }
});

it('shows check-in validation messages instead of a generic 400', async () => {
  const details = {
    code: 'missing_prior_weigh_in',
    message: 'This check-in needs a weigh-in dated before 2026-01-05.',
  };
  vi.stubGlobal(
    'fetch',
    vi.fn(
      async () =>
        new Response(JSON.stringify(details), {
          status: 400,
          headers: { 'content-type': 'application/json' },
        }),
    ),
  );
  await expect(
    api('/check-ins/2026-01-05', { method: 'POST' }),
  ).rejects.toMatchObject({
    status: 400,
    message: details.message,
    details,
  });
});

it('shows plain-text import validation reasons for both API helpers', async () => {
  for (const message of [
    'Goals & Programs would overlap existing dated programs.',
    'Program ends before it starts',
    'Missing goals dependency for targets',
  ]) {
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () =>
          new Response(message, {
            status: 400,
            headers: { 'content-type': 'text/plain; charset=utf-8' },
          }),
      ),
    );
    for (const request of [
      () => api('/data/personal/preview'),
      () => apiOptional('/data/personal/preview'),
    ]) {
      await expect(request()).rejects.toMatchObject({
        message,
        status: 400,
        details: message,
      });
    }
  }
});

it('keeps status-based errors for empty responses and proxy HTML pages', async () => {
  for (const body of ['', '<html>Bad Gateway</html>']) {
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () =>
          new Response(body, {
            status: 502,
            headers: { 'content-type': 'text/html' },
          }),
      ),
    );
    await expect(api('/describe')).rejects.toMatchObject({
      message: 'Request failed (502)',
      status: 502,
      details: null,
    });
  }
});

it('preserves status and authentication notifications when an error body cannot be read', async () => {
  const dispatchEvent = vi.fn();
  vi.stubGlobal('window', { dispatchEvent });
  const response = new Response(null, { status: 401 });
  vi.spyOn(response, 'text').mockRejectedValue(
    new Error('Response stream interrupted'),
  );
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(response));
  await expect(api('/profile')).rejects.toMatchObject({
    message: 'Request failed (401)',
    status: 401,
    details: null,
  });
  expect(dispatchEvent).toHaveBeenCalledTimes(1);
});

it('does not hide HTTP failures behind an empty or unrelated JSON message', async () => {
  for (const details of [
    { message: ' ' },
    { error: 'upstream failure' },
    null,
  ]) {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify(details), { status: 502 })),
    );
    await expect(api('/describe')).rejects.toMatchObject({
      message: 'Request failed (502)',
      status: 502,
    });
  }
});

it('uses same-origin cookies and avoids caching personal API responses', async () => {
  const fetch = vi.fn(
    async (_input: string, _init?: RequestInit) =>
      new Response('{}', { status: 200 }),
  );
  vi.stubGlobal('fetch', fetch);
  await api('/profile');
  await apiOptional('/profile');
  for (const [, options] of fetch.mock.calls) {
    expect(options).toMatchObject({
      credentials: 'same-origin',
      cache: 'no-store',
    });
  }
});

it('notifies the authentication gate of expired cookies and required password changes', async () => {
  const dispatchEvent = vi.fn();
  vi.stubGlobal('window', { dispatchEvent });
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(new Response('', { status: 401 }))
    .mockResolvedValueOnce(
      new Response(JSON.stringify({ code: 'password_change_required' }), {
        status: 403,
      }),
    )
    .mockResolvedValueOnce(new Response('{}', { status: 403 }));
  vi.stubGlobal('fetch', fetch);
  await expect(api('/profile')).rejects.toMatchObject({ status: 401 });
  await expect(apiOptional('/profile')).rejects.toMatchObject({ status: 403 });
  await expect(api('/profile')).rejects.toMatchObject({ status: 403 });
  expect(dispatchEvent).toHaveBeenCalledTimes(2);
  expect(dispatchEvent.mock.calls[0][0].type).toBe('tracker-auth-required');
});

it('preserves optional 404, no-content and ordinary successful responses', async () => {
  const fetch = vi
    .fn()
    .mockResolvedValueOnce(new Response('', { status: 404 }))
    .mockResolvedValueOnce(new Response(null, { status: 204 }))
    .mockResolvedValueOnce(
      new Response(JSON.stringify({ ok: true }), { status: 200 }),
    );
  vi.stubGlobal('fetch', fetch);
  expect(await apiOptional('/missing')).toBeNull();
  expect(await api('/deleted')).toBeUndefined();
  expect(await api('/found')).toEqual({ ok: true });
});

it('JSON init preserves zero, null and omission without transport policy', async () => {
  const { json } = await import('./api');
  expect(json({ value: 0, absent: undefined, clear: null })).toEqual({
    headers: { 'content-type': 'application/json' },
    body: '{"value":0,"clear":null}',
  });
  expect(json(undefined)).toEqual({
    headers: { 'content-type': 'application/json' },
    body: undefined,
  });
});

it('report queries encode values and retain explicit historical calculation dates', async () => {
  const { reportQuery } = await import('./api');
  expect(reportQuery({ date: '2026-01-01', note: 'a & b' }, '2026-01-02')).toBe(
    '?date=2026-01-01&note=a+%26+b&today=2026-01-02',
  );
  vi.useFakeTimers();
  try {
    vi.setSystemTime(new Date(2026, 0, 2, 23, 59));
    expect(reportQuery()).toBe('?today=2026-01-02');
    vi.setSystemTime(new Date(2026, 0, 3, 0, 1));
    expect(reportQuery()).toBe('?today=2026-01-03');
  } finally {
    vi.useRealTimers();
  }
});
