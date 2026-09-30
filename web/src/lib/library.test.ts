import { describe, expect, it } from 'vitest';
import { attentionCount, editLink, stagedMass, type StagedItem } from './library';

describe('user library import staging', () => {
  const item = (category: string, state: StagedItem['state']): StagedItem => ({
    id: category, food_id: null, category, name: 'Soup', payload: '{"grams":null,"servings":4}', state, error: 'Missing mass'
  });
  it('counts attention separately by category without counting queued work as failure', () => {
    const items = [item('recipe', 'needs_review'), item('recipe', 'pending'), item('recipe', 'running'), item('custom', 'needs_review')];
    expect(attentionCount(items, 'recipe')).toBe(1);
    expect(attentionCount(items, 'custom')).toBe(1);
    expect(attentionCount(items, 'import')).toBe(0);
  });
  it('opens actual recipe/custom editors and allows the same food editor for user imports', () => {
    expect(editLink({ id: 'a/b', source: 'recipe' })).toBe('/recipe?edit=a%2Fb');
    expect(editLink({ id: 'custom', source: 'custom' })).toBe('/custom-food?edit=custom');
    expect(editLink({ id: 'import', source: 'import' })).toBe('/custom-food?edit=import');
  });
  it('retains unknown masses rather than guessing', () => {
    expect(stagedMass(item('recipe', 'needs_review'))).toEqual({ grams: null, servings: 4 });
  });
});
