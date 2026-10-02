import { expect, it } from 'vitest';
import { loggingSummary, type AiLoggingStatus } from './ai-logging';

const off: AiLoggingStatus = {
  enabled: false,
  expires_at: null,
  file: '.env/ai-debug-2026-09-30.jsonl',
  stopped_reason: null,
};

it('distinguishes enabled logging from default off without promising deletion', () => {
  expect(loggingSummary(off)).toBe('Detailed AI payload logging is off.');
  expect(
    loggingSummary({
      ...off,
      enabled: true,
      expires_at: '2026-09-30T02:00:00Z',
    }),
  ).toBe('Detailed AI payload logging is on.');
  expect(loggingSummary(off)).not.toMatch(/deleted|removed/);
});

it('explains automatic expiry, file limits and write failures', () => {
  expect(loggingSummary({ ...off, stopped_reason: 'expired' })).toContain(
    'one hour',
  );
  expect(loggingSummary({ ...off, stopped_reason: 'size_limit' })).toContain(
    '10 MiB',
  );
  expect(loggingSummary({ ...off, stopped_reason: 'size_limit' })).toContain(
    'full daily file',
  );
  expect(loggingSummary({ ...off, stopped_reason: 'write_failed' })).toContain(
    'directory and permissions',
  );
});
