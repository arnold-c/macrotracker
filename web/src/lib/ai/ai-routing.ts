export type Provider = 'openai' | 'openrouter' | 'anthropic' | 'gemini';
export interface ModelSelection {
  provider: Provider;
  model: string;
}
export interface AiRoutingConfig {
  tasks: Record<string, ModelSelection>;
  fallback: ModelSelection | null;
}
export const aiProviders: { id: Provider; label: string }[] = [
  { id: 'openai', label: 'OpenAI' },
  { id: 'openrouter', label: 'OpenRouter' },
  { id: 'anthropic', label: 'Anthropic' },
  { id: 'gemini', label: 'Google Gemini' },
];
export const aiTasks = [
  { id: 'label_scan', label: 'Nutrition label parsing' },
  { id: 'food_classifier', label: 'Food decision classifier' },
  { id: 'describe', label: 'AI describe (text parsing)' },
  { id: 'recipe_url', label: 'Recipe web-page parsing' },
  { id: 'recipe_photo', label: 'Cookbook photo parsing' },
  { id: 'serving_lookup', label: 'Serving-size lookup (web search)' },
];

/** Warn about known decision-only models without guessing or rewriting IDs. */
export function modelWarning(
  task: string,
  selection: ModelSelection | null | undefined,
): string | null {
  if (
    task === 'serving_lookup' &&
    selection &&
    selection.provider !== 'openrouter'
  )
    return 'Serving-size lookup currently requires OpenRouter. Other providers are not silently treated as web-enabled.';
  if (!selection || selection.provider !== 'openrouter') return null;
  const model = selection.model.trim();
  if (model === 'typesafe/jev-latest')
    return 'The Jev latest alias needs its leading ~: use ~typesafe/jev-latest, or pin typesafe/jev-1.13.';
  if (
    !model.replace(/^~/, '').startsWith('typesafe/jev-') ||
    task === 'food_classifier'
  )
    return null;
  return task === 'fallback'
    ? 'Jev can cover food decisions only, not text or image parsing. Use a generative image-capable model for a shared fallback across those tasks.'
    : 'Jev returns typed choices, not generated text or extracted labels. Assign it to the food decision classifier, not this task.';
}

/** Changing providers or rotating credentials must not reset a typed model. */
export function withTaskProvider(
  routing: AiRoutingConfig,
  task: string,
  provider: Provider | '',
): AiRoutingConfig {
  const previous = task === 'fallback' ? routing.fallback : routing.tasks[task];
  const selection = provider
    ? { provider, model: previous?.model ?? '' }
    : null;
  if (task === 'fallback') return { ...routing, fallback: selection };
  const tasks = { ...routing.tasks };
  if (selection) tasks[task] = selection;
  else delete tasks[task];
  return { ...routing, tasks };
}

export function normalizedRouting(routing: AiRoutingConfig): AiRoutingConfig {
  const normalize = (selection: ModelSelection) => ({
    provider: selection.provider,
    model: selection.model.trim(),
  });
  return {
    tasks: Object.fromEntries(
      Object.entries(routing.tasks).map(([task, selection]) => [
        task,
        normalize(selection),
      ]),
    ),
    fallback: routing.fallback ? normalize(routing.fallback) : null,
  };
}
