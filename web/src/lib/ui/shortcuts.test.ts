import { describe, expect, it } from 'vitest';
import { matchShortcut, chartRanges } from './shortcuts';

const go = (keys: string, path: string, date = '') =>
  matchShortcut(keys.split(' '), path, date);

describe('contextual keyboard shortcuts', () => {
  it('preserves the selected diary date for logging', () => {
    expect(go('A', '/diary', '2026-01-02')).toEqual({ href: '/foods?date=2026-01-02' });
    expect(go('d', '/diary', '2026-01-02')).toEqual({ href: '/describe?date=2026-01-02' });
    expect(go('b', '/diary', '2026-01-02')).toEqual({ href: '/scan?date=2026-01-02' });
    expect(go('f', '/diary', '2026-01-02')).toEqual({ href: '/custom-food?date=2026-01-02' });
    expect(go('r', '/diary')).toEqual({ href: '/recipe' });
    expect(go('t', '/diary')).toEqual({ href: '/diary' });
    expect(go('w', '/diary')).toEqual({ href: '/weight/new' });
  });
  it('uses report navigation only within progress', () => {
    expect(go('w', '/balance')).toEqual({ href: '/weight' });
    expect(go('c', '/macros')).toEqual({ href: '/balance' });
    expect(go('a', '/foods')).toBeNull();
    expect(chartRanges).toEqual(['1W', '2W', '1M', '3M', '6M', '1Y', 'All time']);
  });
});

describe('go-to sequences', () => {
  it('waits for the second key, then navigates from any page', () => {
    expect(go('g', '/foods')).toBe('pending');
    expect(go('g d', '/foods')).toEqual({ href: '/diary' });
    expect(go('G P', '/library')).toEqual({ href: '/' });
    expect(go('g o', '/')).toEqual({ href: '/goals' });
    expect(go('g l', '/settings')).toEqual({ href: '/library' });
    expect(go('g s', '/weight')).toEqual({ href: '/settings' });
    expect(go('g t', '/diary')).toEqual({ href: '/tutorials' });
  });
  it('lets a sequence take precedence over single-key diary shortcuts', () => {
    expect(go('g d', '/diary', '2026-01-02')).toEqual({ href: '/diary' });
  });
  it('drops unknown sequences', () => {
    expect(go('g x', '/diary')).toBeNull();
  });
});
