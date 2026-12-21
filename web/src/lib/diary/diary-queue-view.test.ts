import { afterEach, describe, expect, it } from 'vitest';
import { get } from 'svelte/store';
import { render } from 'svelte/server';
import DiaryQueue from './DiaryQueue.svelte';
import source from './DiaryQueue.svelte?raw';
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

  it('selects all queued foods or each one for removal together', () => {
    diaryQueue.add([banana, { ...banana, name: 'Apple' }]);
    const body = view({ standalone: false });
    expect(body).toContain('Select all');
    expect(body).toContain('aria-label="Select Banana"');
    expect(body).toContain('aria-label="Select Apple"');
    // Removal appears only once something is selected.
    expect(body).not.toContain('selected</button>');
    expect(source).toContain('onclick={() => remove(...chosen)}');
    expect(source).toContain(
      'selected = allChosen ? [] : items.map((item) => item.id);',
    );
  });

  it('heads the queue with its main macro totals', () => {
    diaryQueue.add([banana]);
    const body = view({ standalone: false });
    const totals = body.indexOf('aria-label="Queued food totals"');
    expect(totals).toBeGreaterThan(-1);
    expect(totals).toBeLessThan(body.indexOf('Select all'));
    for (const macro of ['calories', 'protein', 'carbs', 'fat'])
      expect(body).toContain(`<span class="sr-only">${macro}</span>`);
    expect(source).toContain(
      'const macros = $derived(queueMacros(items, per100g));',
    );
  });

  it("shows an edited food's own macros at its chosen amount", () => {
    const editor = source.split('id={`queue-edit-${item.id}`}')[1];
    expect(editor).toContain(
      '<MacroSummary values={queueMacros([item], per100g)} />',
    );
    expect(editor.indexOf('MacroSummary')).toBeLessThan(
      editor.indexOf('<PortionPicker'),
    );
  });

  it('selects on touch by holding a food, then tapping others', () => {
    expect(source).toContain('use:holdToSelect={() => toggle(item.id, true)}');
    expect(source).toContain('onclick={(event) => tapFood(event, item.id)}');
    const tap = source.split('function tapFood')[1].split('\n  }\n')[0];
    expect(tap).toContain('!chosen.length ||');
    // Holds are ignored inside forms, so foods must sit outside the log form.
    const form = source.split('<form')[1].split('</form>')[0];
    expect(form).not.toContain('queued-food');
  });

  it('removes a food, or its selection, by swiping left as in the diary', () => {
    diaryQueue.add([banana]);
    const body = view({ standalone: false });
    const row = body.split('class="queued-food swipe-row')[1];
    expect(row).toBeDefined();
    // The revealed Remove is touch-only; keyboard users have the action.
    expect(row).toMatch(
      /class="swipe-delete" data-swipe-confirm="" tabindex="-1" aria-hidden="true"/,
    );
    expect(source).toContain('mobileLayout &&');
    expect(source).toContain(
      'remove: () => remove(...swipeDeleteIds(item.id, chosen))',
    );
  });
});
