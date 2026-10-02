import { describe, expect, it } from 'vitest';
import { needsWeighIn } from './weigh-in-reminder';

describe('daily weigh-in reminder', () => {
  const now = new Date(2026, 5, 10, 0, 15);
  it('reminds when there are no measurements or only other dates', () => {
    expect(needsWeighIn([], now)).toBe(true);
    expect(needsWeighIn([{ local_date: '2026-06-09' }], now)).toBe(true);
    expect(needsWeighIn([{ local_date: '2026-06-11' }], now)).toBe(true);
  });
  it('uses the local calendar day and accepts any measurement today', () => {
    expect(
      needsWeighIn(
        [{ local_date: '2026-06-09' }, { local_date: '2026-06-10' }],
        now,
      ),
    ).toBe(false);
  });
});
