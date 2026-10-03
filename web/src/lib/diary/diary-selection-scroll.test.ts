import { describe, expect, it } from 'vitest';
import { selectionScrollDelta } from './diary-selection-scroll';

describe('diary selection positioning', () => {
  it('does not scroll a row that stays visible', () => {
    expect(selectionScrollDelta(400, 400, 200)).toBe(0);
  });
  it('compensates for actions inserted above the timeline', () => {
    expect(selectionScrollDelta(400, 550, 200)).toBe(150);
  });
  it('moves a covered row just below the actions', () => {
    expect(selectionScrollDelta(100, 100, 250)).toBe(-158);
  });
  it('combines layout compensation and clearance in one adjustment', () => {
    expect(selectionScrollDelta(100, 400, 250)).toBe(142);
  });
});
