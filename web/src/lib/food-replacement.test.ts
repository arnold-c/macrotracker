import { expect, it } from 'vitest';
import { withReplacement } from './food-replacement';
it('carries replacement intent through search and scanners', () => {
  expect(withReplacement('/scan', 'entry/1')).toBe('/scan?replace=entry%2F1');
  expect(withReplacement('/foods?date=2026-01-01&barcode=123', 'entry')).toBe(
    '/foods?date=2026-01-01&barcode=123&replace=entry',
  );
  expect(withReplacement('/foods?selected=food', '')).toBe(
    '/foods?selected=food',
  );
});
