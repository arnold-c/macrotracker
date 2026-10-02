import { expect, it } from 'vitest';
import browser from './AiLogs.svelte?raw';
import settings from './AiLogging.svelte?raw';

it('exposes bounded server logs by owner, date and task without rendering raw HTML', () => {
  expect(settings).toContain('<AiLogs />');
  expect(browser).toContain('/admin/accounts');
  expect(browser).toContain('encodeURIComponent(user)');
  expect(browser).toContain('encodeURIComponent(selected)');
  expect(browser).toContain('All tasks');
  expect(browser).toContain('application/x-ndjson');
  expect(browser).not.toContain('{@html');
});
