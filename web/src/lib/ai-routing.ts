export type Provider = 'openai' | 'openrouter' | 'anthropic' | 'gemini';
export interface ModelSelection { provider: Provider; model: string }
export interface AiRoutingConfig { tasks: Record<string, ModelSelection>; fallback: ModelSelection | null }
export const aiProviders: { id: Provider; label: string }[] = [
  { id: 'openai', label: 'OpenAI' }, { id: 'openrouter', label: 'OpenRouter' },
  { id: 'anthropic', label: 'Anthropic' }, { id: 'gemini', label: 'Google Gemini' }
];
export const aiTasks = [
  { id: 'label_scan', label: 'Nutrition label parsing' },
  { id: 'food_classifier', label: 'Food decision classifier' },
  { id: 'describe', label: 'AI describe (text parsing)' },
  { id: 'recipe_url', label: 'Recipe web-page parsing' },
  { id: 'recipe_photo', label: 'Cookbook photo parsing' }
];

/** Changing providers or rotating credentials must not reset a typed model. */
export function withTaskProvider(routing: AiRoutingConfig, task: string, provider: Provider | ''): AiRoutingConfig {
  const previous = task === 'fallback' ? routing.fallback : routing.tasks[task];
  const selection = provider ? { provider, model: previous?.model ?? '' } : null;
  if (task === 'fallback') return { ...routing, fallback: selection };
  const tasks = { ...routing.tasks };
  if (selection) tasks[task] = selection;
  else delete tasks[task];
  return { ...routing, tasks };
}

export function normalizedRouting(routing: AiRoutingConfig): AiRoutingConfig {
  const normalize = (selection: ModelSelection) => ({ provider: selection.provider, model: selection.model.trim() });
  return {
    tasks: Object.fromEntries(Object.entries(routing.tasks).map(([task, selection]) => [task, normalize(selection)])),
    fallback: routing.fallback ? normalize(routing.fallback) : null
  };
}
