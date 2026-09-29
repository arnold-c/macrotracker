export interface ModelSelection { id: string; model: string }
export interface AiRoutingConfig { tasks: Record<string, ModelSelection>; fallback: ModelSelection | null }
export const aiTasks = [
  { id: 'label_scan', label: 'Nutrition label parsing' },
  { id: 'food_classifier', label: 'Food decision classifier (OpenRouter)' },
  { id: 'describe', label: 'AI describe' },
  { id: 'recipe_url', label: 'Recipe web-page parsing' },
  { id: 'recipe_photo', label: 'Cookbook photo parsing' }
];
