import { describe, expect, it } from 'vitest';
import { diarySelectionRange } from './diary-selection';

describe('diary checkbox ranges', () => {
  const displayed = [
    'morning-1',
    'morning-2',
    'noon',
    'evening-1',
    'evening-2',
  ];

  it('includes both bounding entries and crosses hour groups', () => {
    expect(diarySelectionRange(displayed, 'morning-2', 'evening-1')).toEqual([
      'morning-2',
      'noon',
      'evening-1',
    ]);
  });

  it('supports selecting upward in displayed order', () => {
    expect(diarySelectionRange(displayed, 'evening-1', 'morning-2')).toEqual([
      'morning-2',
      'noon',
      'evening-1',
    ]);
  });

  it('keeps a repeated endpoint to a single item', () => {
    expect(diarySelectionRange(displayed, 'noon', 'noon')).toEqual(['noon']);
  });

  it('falls back to the clicked item without a valid anchor', () => {
    expect(diarySelectionRange(displayed, null, 'noon')).toEqual(['noon']);
    expect(diarySelectionRange(displayed, 'previous-day', 'noon')).toEqual([
      'noon',
    ]);
  });
});
