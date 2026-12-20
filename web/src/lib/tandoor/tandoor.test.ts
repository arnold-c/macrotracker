import { expect, it } from 'vitest';
import { connectionInput } from './tandoor';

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
