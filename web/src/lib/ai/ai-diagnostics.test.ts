import { expect, it } from 'vitest';
import {
  classifierLabel,
  traceLabel,
  attemptReason,
  failureTrace,
  type AiAttempt,
} from './ai-diagnostics';

const success: AiAttempt = {
  provider: 'openrouter',
  model: 'configured-classifier',
  returned_model: 'reported-classifier',
  credential_id: '7',
  fallback: false,
  outcome: 'succeeded',
  reason: null,
  elapsed_ms: 100,
  endpoint_override: false,
  http_status: 200,
  request_id: 'gen-123',
};

it('distinguishes classifier decisions from database defaults and user replacements', () => {
  expect(
    classifierLabel(
      { food_id: 'egg', status: 'recommended', trace: null },
      'egg',
    ),
  ).toContain('chosen by');
  expect(
    classifierLabel(
      { food_id: 'egg', status: 'recommended', trace: null },
      'banana',
    ),
  ).toContain('replacement');
  expect(
    classifierLabel({ food_id: null, status: 'failed', trace: null }),
  ).toContain('ordinary database ranking');
  expect(
    classifierLabel({ food_id: null, status: 'disabled', trace: null }),
  ).toContain('No classifier request');
  expect(
    classifierLabel({ food_id: null, status: 'no_candidates', trace: null }),
  ).toContain('No classifier request');
  expect(
    classifierLabel({ food_id: null, status: 'unavailable', trace: null }),
  ).toContain('no usable credentials');
  expect(
    classifierLabel({ food_id: null, status: 'abstained', trace: null }),
  ).toContain('ran but abstained');
});

it('shows the responding model, not a skipped or failed configured model', () => {
  expect(
    traceLabel({
      task: 'food_classifier',
      attempts: [
        { ...success, outcome: 'skipped', reason: 'missing_credential' },
        {
          ...success,
          provider: 'gemini',
          returned_model: 'actual-backup',
          fallback: true,
        },
      ],
    }),
  ).toBe('gemini · actual-backup (fallback)');
  expect(traceLabel({ task: 'describe', attempts: [] })).toBe(
    'No successful model response',
  );
});

it('explains missing credentials, HTTP errors and malformed output', () => {
  expect(
    attemptReason({
      ...success,
      outcome: 'skipped',
      reason: 'missing_credential',
    }),
  ).toContain('no request sent');
  expect(
    attemptReason({ ...success, outcome: 'failed', http_status: 401 }),
  ).toContain('authentication');
  expect(
    attemptReason({ ...success, outcome: 'failed', http_status: 429 }),
  ).toContain('rate limit');
  expect(
    attemptReason({
      ...success,
      outcome: 'failed',
      reason: 'invalid_proposal',
    }),
  ).toContain('invalid choice');
  expect(
    attemptReason({
      ...success,
      outcome: 'failed',
      reason: 'invalid_proposal',
      validation_error: 'empty_unit',
    }),
  ).toContain('unit was empty');
  expect(
    attemptReason({
      ...success,
      outcome: 'failed',
      http_status: 400,
      reason: 'invalid_model',
    }),
  ).toContain('model ID');
  expect(
    attemptReason({
      ...success,
      outcome: 'failed',
      reason: 'unsupported_model_task',
    }),
  ).toContain('no request sent');
});

it('retains attempts when parsing produced no proposals and ignores unrelated error bodies', () => {
  const parsing = {
    task: 'describe',
    attempts: [
      {
        ...success,
        outcome: 'failed' as const,
        reason: 'invalid_proposal',
        validation_error: 'empty_unit',
      },
    ],
  };
  expect(failureTrace({ message: 'No valid food list', parsing })).toEqual(
    parsing,
  );
  for (const details of [
    null,
    'Bad Gateway',
    {},
    { parsing: {} },
    { parsing: { task: 'describe', attempts: [null] } },
  ]) {
    expect(failureTrace(details)).toBeNull();
  }
});
