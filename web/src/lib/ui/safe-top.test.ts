// @ts-expect-error Node type declarations are not installed in this project.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import foodSearch from '../foods/FoodSearch.svelte?raw';
import librarySection from '../foods/LibrarySection.svelte?raw';
import foodLogSheet from '../foods/FoodLogSheet.svelte?raw';
import barcodeScanner from '../foods/BarcodeScanner.svelte?raw';

const styles = readFileSync(new URL('../../app.css', import.meta.url), 'utf8');
/** The first rule whose whole selector is `selector`. */
const rule = (css: string, selector: string) =>
  css.match(new RegExp(`(?:^|\\n)\\s*${selector} \\{[^}]*\\}`))?.[0] ?? '';

describe('top safe area', () => {
  it('defaults to env() so the Android app can override it inline', () => {
    expect(styles).toContain('--safe-top: env(safe-area-inset-top, 0px);');
  });

  it('keeps the page and an opaque strip below the status bar', () => {
    expect(rule(styles, 'body')).toContain('padding-top: var(--safe-top);');
    expect(rule(styles, 'body::before')).toContain('height: var(--safe-top);');
    expect(rule(styles, 'body::before')).toContain('background: var(--bg);');
    expect(barcodeScanner).toContain(
      ':global(html.native-scanning body::before)',
    );
  });

  it('sticks bars and sheets just below it', () => {
    expect(rule(styles, '\\.overview')).toContain(
      'top: calc(var(--safe-top) + 0.5rem);',
    );
    expect(rule(foodSearch, '\\.search-bar')).toContain(
      'top: var(--safe-top);',
    );
    expect(rule(librarySection, '\\.selection-actions')).toContain(
      'top: var(--safe-top);',
    );
    expect(foodLogSheet).toContain(
      'padding: calc(var(--safe-top) + 0.5rem) 1rem 0.5rem;',
    );
    expect(styles + foodLogSheet).not.toContain(
      'env(safe-area-inset-top, 0px) +',
    );
  });
});
