import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import SearchInput from './SearchInput.svelte';
import source from './SearchInput.svelte?raw';
import foodSearch from '../foods/FoodSearch.svelte?raw';
import librarySection from '../foods/LibrarySection.svelte?raw';
import databasePage from '../../routes/library/database/+page.svelte?raw';
import palette from './CommandPalette.svelte?raw';

const box = (props: Record<string, unknown>) =>
  render(SearchInput, { props: { label: 'Search foods', value: '', ...props } })
    .body;

describe('search boxes', () => {
  it('offer a clear button only while there is text to clear', () => {
    expect(box({ value: 'oats' })).toContain('aria-label="Clear search"');
    expect(box({})).not.toContain('aria-label="Clear search"');
  });

  it('draw the clear button everywhere instead of the browser’s', () => {
    expect(source).toContain('::-webkit-search-cancel-button');
    expect(source).toContain('display: none;');
  });

  it('empty the box, tell the parent and keep the cursor (and keyboard)', () => {
    const clear = source.split('function clear()')[1];
    expect(clear).toContain("value = '';\n    onClear();\n    input?.focus();");
    expect(source).toContain(
      'onpointerdown={(event) => event.preventDefault()}',
    );
  });

  it('stay labelled now that the clear button sits beside the input', () => {
    const body = box({ value: 'oats' });
    const id = body.match(/<label for="([^"]+)">Search foods<\/label>/)?.[1];
    expect(id).toBeTruthy();
    expect(body).toContain(`id="${id}"`);
    expect(body).toContain('type="search"');
  });

  it('pass other attributes through to the input', () => {
    const body = box({ placeholder: 'Filter…', 'aria-controls': 'list' });
    expect(body).toContain('placeholder="Filter…"');
    expect(body).toContain('aria-controls="list"');
  });

  it('are used by every search box in the app', () => {
    for (const page of [foodSearch, librarySection, databasePage, palette]) {
      expect(page).toContain('<SearchInput');
      expect(page).not.toContain('type="search"');
    }
  });
});
