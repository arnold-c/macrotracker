import { expect, it } from 'vitest';
import {
  aiTasks,
  aiProviders,
  normalizedRouting,
  withTaskProvider,
  modelWarning,
  type AiRoutingConfig,
} from './ai-routing';

it('keeps web serving lookup separate from recipe parsing and warns on unsupported providers', () => {
  expect(aiTasks.some((task) => task.id === 'serving_lookup')).toBe(true);
  expect(
    modelWarning('serving_lookup', { provider: 'gemini', model: 'a-model' }),
  ).toContain('requires OpenRouter');
  expect(
    modelWarning('serving_lookup', {
      provider: 'openrouter',
      model: 'vendor/model',
    }),
  ).toBeNull();
  expect(
    modelWarning('serving_lookup', {
      provider: 'openrouter',
      model: '~typesafe/jev-latest',
    }),
  ).toContain('typed choices');
  const routing = withTaskProvider(
    { tasks: {}, fallback: null },
    'serving_lookup',
    'openrouter',
  );
  expect(routing.tasks.recipe_url).toBeUndefined();
});

it('allows every classifier provider without needing a token', () => {
  for (const { id: provider } of aiProviders) {
    const draft = withTaskProvider(
      { tasks: {}, fallback: null },
      'food_classifier',
      provider,
    );
    draft.tasks.food_classifier.model = 'my-new-decision-model';
    expect(normalizedRouting(draft).tasks.food_classifier).toEqual({
      provider,
      model: 'my-new-decision-model',
    });
    expect(JSON.stringify(draft)).not.toContain('token');
  }
});

it('preserves manually entered models while changing providers', () => {
  const saved: AiRoutingConfig = {
    tasks: { describe: { provider: 'openai', model: 'my-description-model' } },
    fallback: { provider: 'gemini', model: 'my-backup-model' },
  };
  const changed = withTaskProvider(saved, 'describe', 'anthropic');
  expect(changed.tasks.describe).toEqual({
    provider: 'anthropic',
    model: 'my-description-model',
  });
  expect(saved.tasks.describe.provider).toBe('openai');
  expect(withTaskProvider(saved, 'fallback', 'openai').fallback?.model).toBe(
    'my-backup-model',
  );
  expect(
    withTaskProvider(saved, 'describe', '').tasks.describe,
  ).toBeUndefined();
  expect(withTaskProvider(saved, 'fallback', '').fallback).toBeNull();
});

it('warns about the exact Jev alias and decision-only tasks without rewriting selections', () => {
  const invalid = {
    provider: 'openrouter' as const,
    model: 'typesafe/jev-latest',
  };
  expect(modelWarning('food_classifier', invalid)).toContain('leading ~');
  expect(invalid.model).toBe('typesafe/jev-latest');
  for (const model of ['~typesafe/jev-latest', 'typesafe/jev-1.13']) {
    const selected = { provider: 'openrouter' as const, model };
    expect(modelWarning('food_classifier', selected)).toBeNull();
    expect(modelWarning('describe', selected)).toContain('typed choices');
    expect(modelWarning('label_scan', selected)).toContain('extracted labels');
    expect(modelWarning('fallback', selected)).toContain('food decisions only');
  }
  expect(
    modelWarning('describe', {
      provider: 'openrouter',
      model: 'future-vendor/new-model',
    }),
  ).toBeNull();
  expect(modelWarning('describe', null)).toBeNull();
});

it('saves only provider/model pairs and trims manual model IDs', () => {
  const draft: AiRoutingConfig = {
    tasks: {
      label_scan: {
        provider: 'openrouter',
        model: ' vendor/new-vision-model ',
      },
    },
    fallback: { provider: 'openai', model: ' backup ' },
  };
  expect(normalizedRouting(draft)).toEqual({
    tasks: {
      label_scan: { provider: 'openrouter', model: 'vendor/new-vision-model' },
    },
    fallback: { provider: 'openai', model: 'backup' },
  });
  expect(draft.fallback?.model).toBe(' backup ');
});
