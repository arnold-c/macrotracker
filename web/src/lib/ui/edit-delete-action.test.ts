import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import EditDeleteAction from './EditDeleteAction.svelte';

describe('shared edit/delete actions', () => {
  it('renders an edit link with the diary icon and reserved label width', () => {
    const { body } = render(EditDeleteAction, {
      props: {
        kind: 'edit',
        href: '/recipe?edit=milk',
        ariaLabel: 'Edit Milk',
      },
    });
    expect(body).toContain('<a');
    expect(body).toContain('href="/recipe?edit=milk"');
    expect(body).toContain('aria-label="Edit Milk"');
    expect(body).toContain('icon-action');
    expect(body).toContain('lucide-pencil');
    expect(body).toContain('data-label="Edit"');
    expect(body).toContain('aria-hidden="true"');
  });
  it('keeps destructive buttons non-submitting, disabled and burgundy', () => {
    const { body } = render(EditDeleteAction, {
      props: {
        kind: 'delete',
        label: 'Delete',
        ariaLabel: 'Delete Milk',
        disabled: true,
        danger: true,
      },
    });
    expect(body).toContain('<button');
    expect(body).toContain('type="button"');
    expect(body).toContain('disabled');
    expect(body).toContain('danger');
    expect(body).toContain('lucide-trash-2');
    expect(body).toContain('data-label="Delete"');
    expect(body).toContain('aria-label="Delete Milk"');
  });
  it('preserves queue disclosure semantics', () => {
    const { body } = render(EditDeleteAction, {
      props: {
        kind: 'edit',
        label: 'Hide',
        expanded: true,
        controls: 'queue-edit-milk',
      },
    });
    expect(body).toContain('aria-expanded="true"');
    expect(body).toContain('aria-controls="queue-edit-milk"');
    expect(body).toContain('data-label="Hide"');
  });
});
