import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import AddFoodActions from './AddFoodActions.svelte';
import searchSource from './FoodSearch.svelte?raw';
import queueSource from '../diary/DiaryQueue.svelte?raw';
import foodsPage from '../../routes/foods/+page.svelte?raw';

/** The opening tag of the button containing `text`. */
function buttonTag(body: string, text: string): string {
  const button = body.split('<button').find((part) => part.includes(text));
  return button?.split('>')[0] ?? '';
}

const props = {
  date: '2026-11-03',
  time: '08:30',
  queued: 0,
  onLog: () => {},
  onRecipe: () => {},
};

describe('add food actions', () => {
  it('cannot log or build a recipe from an empty queue', () => {
    const { body } = render(AddFoodActions, { props });
    expect(buttonTag(body, 'Log queued foods')).toContain('disabled');
    expect(buttonTag(body, 'Turn into')).toContain('disabled');
    expect(body).not.toContain('queued-count');
  });

  it('shows the queued count and carries the logging time to other flows', () => {
    const { body } = render(AddFoodActions, { props: { ...props, queued: 3 } });
    expect(body).toContain('Log queued foods (3)');
    expect(body).toContain('href="/scan?date=2026-11-03&amp;time=08%3A30"');
    expect(body).toContain('href="/describe?date=2026-11-03&amp;time=08%3A30"');
  });

  it('offers AI ranking only while results can be ranked', () => {
    expect(render(AddFoodActions, { props }).body).not.toContain(
      'Suggest best match',
    );
    const { body } = render(AddFoodActions, {
      props: { ...props, classify: () => {} },
    });
    expect(body).toContain('Suggest best match');
  });

  it('folds secondary actions behind an ellipsis only on narrow screens', () => {
    const { body } = render(AddFoodActions, { props });
    expect(body).toContain('aria-label="More ways to add food"');
    expect(body).toContain('aria-expanded="false"');
  });
});

describe('add food page layout', () => {
  it('pins the header and search box and moves settings to the bottom', () => {
    expect(searchSource).toContain('<div class="search-bar">');
    expect(searchSource).toContain('position: sticky;');
    const page = searchSource.split("{#if layout === 'page'}\n  {@render children")[1];
    expect(page).toContain('{@render macroToggle()}');
    expect(page).toContain('{@render sourceSettings()}');
    expect(foodsPage).toContain('layout="page"');
  });

  it('drops the queue heading, footer and custom food link from the add food page', () => {
    expect(queueSource).toContain(
      '{#if standalone}<h2>Queue for {date} · {items.length}</h2>{/if}',
    );
    expect(queueSource).toContain(
      '{#if standalone}\n        <form class="queue-actions" onsubmit={log}>',
    );
    expect(foodsPage).toContain('<DiaryQueue {date} standalone={false} />');
    expect(foodsPage).not.toContain('Create a custom food');
  });
});
