import { expect, it } from 'vitest';
import { attentionLinks, connectionInput, type TandoorLinked } from './tandoor';

it('lists changed then removed links, omitting current ones', () => {
  const link = (food_id: string, state: TandoorLinked['state']) => ({
    food_id,
    name: food_id,
    tandoor_id: 1,
    state,
    checked_at: null,
  });
  expect(
    attentionLinks([
      link('gone', 'removed'),
      link('soup', 'current'),
      link('stew', 'changed'),
    ]).map((l) => l.food_id),
  ).toEqual(['stew', 'gone']);
});

it('keeps the saved token when the token field is blank', () => {
  expect(connectionInput(' https://recipes.example.com ', '  ', true)).toEqual({
    base_url: 'https://recipes.example.com',
    watch: true,
  });
  expect(connectionInput('https://r.example', ' tda_x ', false)).toEqual({
    base_url: 'https://r.example',
    token: 'tda_x',
    watch: false,
  });
});
