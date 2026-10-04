import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import DiaryDateTime from './DiaryDateTime.svelte';
import { diaryTime } from './diary-queue';

const date = '2026-10-03';
const time = '09:45';

describe('diary logging date and time', () => {
  it('shows separate date and time selectors with the current destination', () => {
    const { body } = render(DiaryDateTime, { props: { date, time } });
    expect(body).toContain('type="date"');
    expect(body).toContain(`value="${date}"`);
    expect(body).toContain('type="time"');
    expect(body).toContain(`value="${time}"`);
  });

  it('shows a date selector before scanning, with time chosen after the scan', () => {
    const { body } = render(DiaryDateTime, {
      props: { date, showTime: false },
    });
    expect(body).toContain('type="date"');
    expect(body).not.toContain('type="time"');
  });

  it('disables both selectors during logging', () => {
    const { body } = render(DiaryDateTime, {
      props: { date, time, disabled: true },
    });
    expect(body.match(/disabled/g)).toHaveLength(2);
  });

  it('uses the chosen destination date and time in the logging payload', () => {
    const draft = diaryTime(date, time);
    const eaten = new Date(draft.eaten_at);
    expect(draft.local_date).toBe(date);
    expect([
      eaten.getFullYear(),
      eaten.getMonth() + 1,
      eaten.getDate(),
      eaten.getHours(),
      eaten.getMinutes(),
    ]).toEqual([2026, 10, 3, 9, 45]);
    expect(() => diaryTime('', time)).toThrow('valid');
    expect(() => diaryTime(date, '')).toThrow('valid');
  });
});
