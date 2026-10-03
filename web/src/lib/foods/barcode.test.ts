import { expect, it } from 'vitest';
import { preferredBarcodeMatch } from './food-search';

it('prefers the corrected custom food over the catalogue barcode match', () => {
  const catalogue = { source: 'off', name: 'Old listing' };
  const correction = { source: 'custom', name: 'My corrected food' };
  expect(preferredBarcodeMatch([catalogue, correction])).toBe(correction);
  expect(preferredBarcodeMatch([catalogue])).toBe(catalogue);
  expect(
    preferredBarcodeMatch([
      catalogue,
      { source: 'usda', name: 'Other listing' },
    ]),
  ).toBeUndefined();
});
