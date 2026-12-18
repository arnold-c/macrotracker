import { describe, expect, it } from 'vitest';
import {
  activeScheme,
  builtInSchemes,
  colourTokens,
  deleteScheme,
  duplicateScheme,
  emptySchemeState,
  normaliseHex,
  parseSchemeState,
  schemeOverrides,
  selectScheme,
  updateScheme,
} from './colour-schemes';
// The browser project's types omit Node; Vitest provides this test-only API.
// @ts-expect-error Node type declarations are not installed in this project.
import { readFileSync } from 'node:fs';

const styles = readFileSync(new URL('../../app.css', import.meta.url), 'utf8');
const darkStart = styles.indexOf(":root[data-theme='dark'] {");
const blocks = {
  light: styles.slice(styles.indexOf(':root {'), darkStart),
  dark: styles.slice(darkStart, styles.indexOf('\n}', darkStart)),
};

describe('built-in schemes', () => {
  it.each(['light', 'dark'] as const)(
    'match every %s base colour declared in app.css',
    (base) => {
      for (const token of colourTokens) {
        const declared = blocks[base].match(
          new RegExp(`\\n\\s+--${token}:\\s*(#[0-9a-f]{6});`),
        )?.[1];
        expect(declared, `--${token}`).toBe(
          builtInSchemes[base].colours[token],
        );
      }
    },
  );

  it('are not overridden inline: app.css already holds their colours', () => {
    expect(schemeOverrides(builtInSchemes.light)).toEqual({});
    expect(schemeOverrides(builtInSchemes.dark)).toEqual({});
  });
});

describe('saved scheme state', () => {
  it('falls back to the built-in schemes for missing or broken data', () => {
    for (const json of [null, '', 'not json', '42', '{"custom":"x"}'])
      expect(parseSchemeState(json)).toEqual(emptySchemeState());
  });

  it('keeps valid custom schemes and repairs bad colours from their base', () => {
    const state = parseSchemeState(
      JSON.stringify({
        custom: [
          {
            id: 'a',
            name: 'Mine',
            base: 'dark',
            colours: { accent: '#ABCDEF', bg: 'red' },
          },
          { id: 'a', name: 'Duplicate id', base: 'dark', colours: {} },
          { id: 'default-light', name: 'Shadow', base: 'light', colours: {} },
          { id: 'b', name: 'No base', colours: {} },
        ],
        selected: { light: 'a', dark: 'a' },
      }),
    );
    expect(state.custom.map((scheme) => scheme.id)).toEqual(['a']);
    const mine = state.custom[0];
    expect(mine.colours.accent).toBe('#abcdef');
    expect(mine.colours.bg).toBe(builtInSchemes.dark.colours.bg);
    expect(Object.keys(mine.colours).sort()).toEqual([...colourTokens].sort());
    // A dark scheme cannot be the light mode's scheme.
    expect(state.selected).toEqual({ light: 'default-light', dark: 'a' });
  });
});

describe('typed hex codes', () => {
  it('accepts six or three digits, with or without #, in any case', () => {
    expect(normaliseHex('#C2410C')).toBe('#c2410c');
    expect(normaliseHex(' c2410c ')).toBe('#c2410c');
    expect(normaliseHex('#f80')).toBe('#ff8800');
    expect(normaliseHex('F80')).toBe('#ff8800');
  });

  it('rejects partial or invalid codes', () => {
    for (const text of [
      '',
      '#',
      '#c241',
      '#c2410',
      '#c2410cc',
      'orange',
      '#ggg',
    ])
      expect(normaliseHex(text)).toBeNull();
  });
});

describe('editing schemes', () => {
  const start = emptySchemeState();

  it('duplicates into an editable copy used for its mode at once', () => {
    const state = duplicateScheme(start, builtInSchemes.dark, 'copy');
    const copy = state.custom[0];
    expect(copy).toMatchObject({
      id: 'copy',
      name: 'Default dark copy',
      base: 'dark',
    });
    expect(copy.colours).not.toBe(builtInSchemes.dark.colours);
    expect(state.selected.dark).toBe('copy');
    expect(activeScheme(state, 'dark')).toBe(copy);
    expect(Object.keys(schemeOverrides(copy))).toHaveLength(
      colourTokens.length,
    );
    const again = duplicateScheme(state, builtInSchemes.dark, 'copy-2');
    expect(again.custom[1].name).toBe('Default dark copy 2');
  });

  it('changes only custom schemes, without touching the built-ins', () => {
    let state = duplicateScheme(start, builtInSchemes.light, 'mine');
    state = updateScheme(state, 'mine', { colour: ['accent', '#123456'] });
    state = updateScheme(state, 'mine', { name: 'Sunset' });
    expect(state.custom[0]).toMatchObject({ name: 'Sunset' });
    expect(state.custom[0].colours.accent).toBe('#123456');
    expect(builtInSchemes.light.colours.accent).not.toBe('#123456');
    expect(updateScheme(state, 'default-light', { name: 'x' })).toEqual(state);
  });

  it('only selects a scheme for the mode it was made for', () => {
    const state = duplicateScheme(start, builtInSchemes.light, 'mine');
    expect(selectScheme(state, 'dark', 'mine')).toBe(state);
    expect(selectScheme(state, 'light', 'default-light').selected.light).toBe(
      'default-light',
    );
  });

  it('returns a mode to its built-in scheme when its scheme is deleted', () => {
    const state = deleteScheme(
      duplicateScheme(start, builtInSchemes.dark, 'gone'),
      'gone',
    );
    expect(state.custom).toEqual([]);
    expect(state.selected.dark).toBe('default-dark');
    expect(activeScheme(state, 'dark')).toBe(builtInSchemes.dark);
  });
});
