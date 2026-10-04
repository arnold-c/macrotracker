import { describe, expect, it } from 'vitest';
import source from './PortionPicker.svelte?raw';

// Guard the shared quantity control used by diary, queue and food editors.
describe('touch quantity editing', () => {
  it('selects text only for a coarse pointer and keeps a decimal keyboard', () => {
    expect(source).toContain("matchMedia('(pointer: coarse)')");
    expect(source).toContain("input.type = 'text'");
    expect(source).toContain('input.select()');
    expect(source).toContain('inputmode="decimal"');
  });
  it('parses text explicitly and does not treat an empty input as zero', () => {
    expect(source).toContain("value === '' ? NaN : Number(value)");
    expect(source).toMatch(/onblur=\{\(\) => \(?touchEditing = false\)?\}/);
  });
});
