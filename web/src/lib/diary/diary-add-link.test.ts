import { expect, it } from 'vitest';
import { withDiaryTime } from './diary-add-link';
import { withReplacement } from '../foods/food-replacement';

it('preserves date, barcode and selection through scanner/custom-food handoffs', () => {
  const link = withReplacement(
    '/foods?date=2026-01-02&barcode=123&selected=food',
    '',
    '00:00',
  );
  const params = new URL(link, 'https://tracker.test').searchParams;
  expect(params.get('date')).toBe('2026-01-02');
  expect(params.get('time')).toBe('00:00');
  expect(params.get('barcode')).toBe('123');
  expect(params.get('selected')).toBe('food');
});

it('keeps replacement intent and lets a changed time supersede the previous time', () => {
  const link = withReplacement(
    '/scan?date=2026-01-02&time=08%3A00',
    'entry',
    '23:00',
  );
  const params = new URL(link, 'https://tracker.test').searchParams;
  expect(params.getAll('time')).toEqual(['23:00']);
  expect(params.get('replace')).toBe('entry');
  expect(withDiaryTime('/scan', '')).toBe('/scan');
});
