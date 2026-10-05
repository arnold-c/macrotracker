import { expect, it } from 'vitest';
import { SHADOW_ITEM_MARKER_PROPERTY_NAME, TRIGGERS } from 'svelte-dnd-action';
import type { DiaryEntry } from '../api';
import {
  diaryHours,
  diaryHourLabel,
  isEmptyHour,
  isShadowEntry,
  hourPreview,
} from './diary-hours';
import diary from '../../routes/diary/+page.svelte?raw';

const entry = (
  id: string,
  eaten_at: string,
  time_zone = 'UTC',
): DiaryEntry => ({
  id,
  food_id: 'food',
  food_name: 'Food',
  brand: null,
  portion_id: 'portion',
  portion_name: 'g',
  quantity: 10,
  grams: 10,
  eaten_at,
  local_date: '2026-01-02',
  time_zone,
  nutrients: [{ key: 'energy', amount: 40 }],
});

it('keeps the compact default and shows all 24 empty hours only when requested', () => {
  expect(diaryHours([])).toEqual([]);
  const hours = diaryHours([], true);
  expect(hours.map((group) => group.hour)).toEqual(
    Array.from({ length: 24 }, (_, h) => String(h).padStart(2, '0')),
  );
  expect(
    hours.every(
      (group) =>
        group.items.length === 0 && group.totals.every((total) => total === 0),
    ),
  ).toBe(true);
});

it('includes both endpoints of a daytime range', () => {
  expect(diaryHours([], true, 7, 9).map((group) => group.hour)).toEqual([
    '07',
    '08',
    '09',
  ]);
  expect(diaryHours([], true, 7, 7).map((group) => group.hour)).toEqual(['07']);
});

it('includes midnight in a wrapping range without changing the diary date order', () => {
  const hours = diaryHours([], true, 7, 0).map((group) => group.hour);
  expect(hours).toEqual([
    '00',
    ...Array.from({ length: 17 }, (_, hour) =>
      String(hour + 7).padStart(2, '0'),
    ),
  ]);
  expect(diaryHours([], true, 22, 2).map((group) => group.hour)).toEqual([
    '00',
    '01',
    '02',
    '22',
    '23',
  ]);
});

it('never hides logged foods outside the configured empty-hour range', () => {
  const entries = [entry('early', '2026-01-02T03:15:00Z')];
  const hours = diaryHours(entries, true, 7, 8);
  expect(hours.map((group) => group.hour)).toEqual(['03', '07', '08']);
  expect(hours[0].items).toEqual(entries);
  expect(hours[0].totals[0]).toBe(40);
  expect(diaryHours(entries, false, 7, 8)).toEqual(diaryHours(entries));
});

it('keeps empty-hour presentation stable when a drag preview inserts a shadow', () => {
  const moved = entry('moving', '2026-01-02T07:15:00Z');
  const groups = diaryHours([moved], true, 7, 8);
  expect(groups.map(({ empty }) => empty)).toEqual([false, true]);
  groups[1].items = [moved];
  expect(groups[1].empty).toBe(true);
  expect(
    diaryHours([{ ...moved, eaten_at: '2026-01-02T08:00:00Z' }], true, 7, 8)
      .map(({ empty }) => empty),
  ).toEqual([true, false]);
});

it('collapses the source only after its drag preview leaves and expands on return', () => {
  const moved = entry('moving', '2026-01-02T07:15:00Z');
  let source = diaryHours([moved])[0];
  const shadow = { ...moved, [SHADOW_ITEM_MARKER_PROPERTY_NAME]: true };
  const loggedItems = source.items;
  // Selection alone does not replace items.
  expect(isEmptyHour(source)).toBe(false);
  for (const trigger of [TRIGGERS.DRAG_STARTED, TRIGGERS.DRAGGED_OVER_INDEX]) {
    source = hourPreview(source, [shadow], trigger);
    expect(isEmptyHour(source)).toBe(false);
    expect(source.previewOutside).toBe(false);
  }
  expect(loggedItems).toEqual([moved]); // Preview updates never mutate saved rows.
  for (const trigger of [TRIGGERS.DRAGGED_ENTERED_ANOTHER, TRIGGERS.DRAGGED_LEFT]) {
    source = hourPreview(source, [], trigger);
    expect(isEmptyHour(source)).toBe(true);
  }
  expect(source.empty).toBe(false); // Saved occupancy has not changed.
  source = hourPreview(source, [shadow], TRIGGERS.DRAGGED_ENTERED);
  expect(isEmptyHour(source)).toBe(false);
  expect(source.previewOutside).toBe(false);
});

it('does not retain fallback shadow space outside all zones or discard real entries', () => {
  const moved = entry('moving', '2026-01-02T07:15:00Z');
  const remaining = entry('remaining', '2026-01-02T07:30:00Z');
  const shadow = { ...moved, [SHADOW_ITEM_MARKER_PROPERTY_NAME]: true };
  let source = diaryHours([moved])[0];
  source = hourPreview(source, [shadow], TRIGGERS.DRAGGED_LEFT_ALL);
  expect(source.items).toEqual([shadow]); // Retained for the library's finalize.
  expect(source.previewOutside && isShadowEntry(source.items[0])).toBe(true);
  expect(isEmptyHour(source)).toBe(true);
  source = hourPreview(source, [remaining, shadow], TRIGGERS.DRAGGED_LEFT_ALL);
  expect(source.items).toEqual([remaining, shadow]);
  expect(isShadowEntry(remaining)).toBe(false);
  expect(isEmptyHour(source)).toBe(false);
  // Outside-drop finalize restores the real item; cancel rebuilds saved entries.
  source.items = [moved];
  source.previewOutside = false;
  expect(isEmptyHour(source)).toBe(false);
  expect(isEmptyHour(diaryHours([moved])[0])).toBe(false);
  const target = hourPreview(
    diaryHours([], true, 8, 8)[0],
    [shadow],
    TRIGGERS.DRAGGED_ENTERED,
  );
  expect(target.items).toEqual([shadow]);
  expect(target.previewOutside).toBe(false);
  expect(isEmptyHour(target)).toBe(true);
});

it('reserves measurable empty list geometry and hides only empty-hour macro summaries', () => {
  // Node cannot exercise browser hit-testing. Guard the list's actual size
  // floor; real desktop/mobile drops remain an acceptance check.
  expect(diary).toMatch(/<ul\s+class="diary-drop-zone"\s+style="min-height: 2\.75rem"/);
  expect(diary).toMatch(/\{#if !emptyHour\}\s*<MacroSummary/);
  // Compact targets follow the pointer, not the center of a tall dragged row.
  expect(diary).toContain('useCursorForDetection: true');
  // The mobile header shares the drop-list grid row: it must not stretch and
  // center its label in the space reserved for the incoming shadow entry.
  expect(diary).toContain("style:align-self={emptyHour ? 'start' : undefined}");
  expect(diary).toContain('{@const emptyHour = isEmptyHour(group)}');
  expect(diary).toContain('class:empty-hour={emptyHour}');
  expect(diary).toContain('hourPreview(group, event.detail.items, event.detail.info.trigger)');
  expect(diary).toContain('class:away-shadow={group.previewOutside && isShadowEntry(entry)}');
  expect(diary).toContain('morphDisabled: group.previewOutside');
  expect(diary).toContain('dropAnimationDisabled: group.previewOutside');
  expect(diary).toContain('group.previewOutside = false');
});

it('persists empty-hour preferences independently in each diary layout', () => {
  expect(diary).toContain('aria-pressed={showAllHours}');
  expect(diary).toContain('aria-controls="diary-timeline"');
  expect(diary).toContain("{ diary_show_all_hours_mobile: next } : { diary_show_all_hours: next }");
  expect(diary).toContain('mobileLayout ? mobileHours : desktopHours');
  expect(diary).toContain("showAllHours ? 'Hide empty hours' : 'Show empty hours'");
  // Readiness and an in-flight move/save prevent overwriting an initial load or
  // rebuilding the timeline during a held drag. Failures keep the prior value.
  expect(diary).toContain('!hourPreferencesReady || savingHours || transferring || !!dropHour');
});
it('labels noon and midnight without ambiguous AM/PM hours', () => {
  expect(diaryHourLabel(0)).toBe('Midnight (12 AM)');
  expect(diaryHourLabel(7)).toBe('7 AM');
  expect(diaryHourLabel(12)).toBe('12 PM');
  expect(diaryHourLabel(23)).toBe('11 PM');
});

it('preserves logged entries, local hour grouping and totals in either display mode', () => {
  const entries = [
    entry('late', '2026-01-02T23:59:00Z'),
    entry('early', '2026-01-02T05:30:00Z', 'America/Toronto'),
    entry('early-2', '2026-01-02T00:15:00Z'),
  ];
  const compact = diaryHours(entries);
  expect(compact.map((group) => group.hour)).toEqual(['00', '23']);
  expect(compact[0].items.map((item) => item.id)).toEqual(['early', 'early-2']);
  expect(compact[0].totals[0]).toBe(80);
  expect(
    diaryHours(entries, true).filter((group) => group.items.length),
  ).toEqual(compact);
});
