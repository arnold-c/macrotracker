import { afterEach, describe, expect, it } from 'vitest';
import { get } from 'svelte/store';
import { render } from 'svelte/server';
import DiaryQueue from './DiaryQueue.svelte';
import { diaryQueue, type QueuedFood } from './diary-queue';

const date = '2026-11-03';
const banana: Omit<QueuedFood, 'id'> = {
  food_id: 'banana',
  name: 'Banana',
  brand: null,
  portions: [{ id: 'medium', name: '1 medium', grams: 118 }],
  portion_id: 'medium',
  quantity: 2,
  eaten_at: '2026-11-03T12:00:00Z',
  local_date: date,
  time_zone: 'UTC',
};
const view = (props: Record<string, unknown> = {}) =>
  render(DiaryQueue, { props: { date, ...props } }).body;

afterEach(() => {
  for (const item of get(diaryQueue).items) diaryQueue.remove(item.id);
});

describe('queue view', () => {
  it('heads a standalone queue with its date and log action', () => {
    diaryQueue.add([banana]);
    const body = view();
    expect(body).toContain(`Queue for ${date} · 1`);
    expect(body).toContain('Log queued foods');
  });

  it('leaves the date and logging to a page that supplies them', () => {
    diaryQueue.add([banana]);
    const body = view({ standalone: false });
    expect(body).toContain('Banana');
    expect(body).not.toContain('Queue for');
    expect(body).not.toContain('Log queued foods');
  });
});
