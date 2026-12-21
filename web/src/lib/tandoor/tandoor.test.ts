import { expect, it } from 'vitest';
import {
  attentionLinks,
  bulkImportMessage,
  connectionInput,
  hostList,
  reviewLink,
  updateNotice,
  type TandoorLinked,
} from './tandoor';

it('summarizes what a pulled update keeps, drops and needs reviewed', () => {
  const notice = updateNotice(
    {
      name: 'Soup',
      servings: 4,
      ingredients: [{ reviewed_grams: 480 }, {}, {}],
      removed: ['100 ml cream'],
      local: [{ food_id: 'pepper', name: 'Pepper', grams: 2 }],
    },
    612.345,
  );
  expect(notice).toContain('1 unchanged line keeps your matches');
  expect(notice).toContain('2 new or changed lines need review');
  expect(notice).toContain('Removed in Tandoor: 100 ml cream.');
  expect(notice).toContain('Kept ingredients you added: Pepper.');
  expect(notice).toContain('still 612.3 g');
  expect(reviewLink('food 1', 'u/1')).toBe(
    '/recipe?edit=food%201&tandoorUpdate=u%2F1',
  );
});

it('lists changed then removed links, omitting current ones', () => {
  const link = (food_id: string, state: TandoorLinked['state']) => ({
    food_id,
    name: food_id,
    tandoor_id: 1,
    state,
    checked_at: null,
    pending_update: null,
  });
  expect(
    attentionLinks([
      link('gone', 'removed'),
      link('soup', 'current'),
      link('stew', 'changed'),
    ]).map((l) => l.food_id),
  ).toEqual(['stew', 'gone']);
});

it('reports what a bulk import queued', () => {
  const queued = [{ tandoor_id: 1, name: 'Soup' }];
  expect(
    bulkImportMessage({ queued, skipped: 2, found: 5, complete: true }),
  ).toBe(
    'Found 5 recipes in Tandoor. 1 is waiting for review in Library → Recipes; recipes already in your Library are not queued. 2 skipped.',
  );
  expect(
    bulkImportMessage({ queued: [], skipped: 0, found: 5000, complete: false }),
  ).toContain('only the first 5000');
});

it('splits private hosts on lines, commas and spaces', () => {
  expect(hostList(' recipes.example.com\n\ntandoor.lan, nas.lan ')).toEqual([
    'recipes.example.com',
    'tandoor.lan',
    'nas.lan',
  ]);
  expect(hostList('  ')).toEqual([]);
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
