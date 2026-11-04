import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import FoodLogSheet from './FoodLogSheet.svelte';
import sheetSource from './FoodLogSheet.svelte?raw';
import pickerSource from './PortionPicker.svelte?raw';
import foodsPage from '../../routes/foods/+page.svelte?raw';
import type { FoodDetail } from './food-detail';

const detail: FoodDetail = {
  name: 'Banana',
  brand: null,
  barcodes: [],
  portions: [
    { id: 'medium', name: '1 medium', grams: 118 },
    { id: '1g', name: '1 g', grams: 1 },
  ],
  default_portion_id: 'medium',
  default_quantity: 1,
  nutrients: [{ key: 'energy_kcal', amount_per_100g: 89 }],
  portion_reference: null,
};
const props = {
  food: { id: 'banana', name: 'Banana', brand: null, source: 'usda' },
  detail,
  portionId: 'medium',
  quantity: 2,
  onBack: () => {},
  onsubmit: () => {},
};

describe('food log sheet', () => {
  it('places the amount and log/queue actions after the nutrition', () => {
    const { body } = render(FoodLogSheet, { props });
    const nutrition = body.indexOf('Nutrition preview');
    const amount = body.indexOf('Quantity');
    expect(nutrition).toBeGreaterThan(-1);
    expect(amount).toBeGreaterThan(nutrition);
    expect(body.indexOf('value="queue"')).toBeGreaterThan(amount);
    expect(body).toContain('For 236 g');
  });

  it('offers only replacement when replacing an entry', () => {
    const { body } = render(FoodLogSheet, {
      props: { ...props, replacing: true },
    });
    expect(body).toContain('Replace food');
    expect(body).not.toContain('value="queue"');
  });

  it('only queues once foods are queued', () => {
    const { body } = render(FoodLogSheet, {
      props: { ...props, queueOnly: true },
    });
    expect(body).toContain('value="queue"');
    expect(body).not.toContain('value="log"');
    // Replacing never queues.
    const replacing = render(FoodLogSheet, {
      props: { ...props, queueOnly: true, replacing: true },
    }).body;
    expect(replacing).toContain('Replace food');
    expect(foodsPage).toContain('queueOnly={queued.length > 0}');
    const log = foodsPage.split('async function log(')[1];
    expect(log).toContain('(queued.length > 0 ||');
  });

  it('waits for the food before showing the amount', () => {
    const { body } = render(FoodLogSheet, { props: { ...props, detail: null } });
    expect(body).toContain('Loading food…');
    expect(body).not.toContain('Quantity');
  });

  it('fills the visible screen on mobile, above any on-screen keyboard', () => {
    expect(sheetSource).toContain('use:fitVisualViewport');
    expect(sheetSource).toContain('height: var(--viewport-height, 100dvh);');
    expect(sheetSource).toContain('@media (max-width: 899.98px)');
  });
});

describe('quick amount entry on mobile', () => {
  it('raises the decimal keypad within the tap and hands it to the quantity', () => {
    const tap = foodsPage.split('function tap(food: Food)')[1].split('async function choose')[0];
    expect(tap).toContain('focusQuantity = isMobileViewport()');
    expect(tap).toContain('keypadProxy.focus(');
    expect(foodsPage).toContain('inputmode="decimal"');
    expect(foodsPage).toContain('onSelect={tap}');
    expect(pickerSource).toContain(
      'if (focusQuantity) quantityInput.focus({ preventScroll: true });',
    );
  });

  it('returns to the search box after queuing a food', () => {
    const queued = foodsPage.split('if (queue) {')[1].split('} else {')[0];
    expect(queued).toContain("query = '';");
    expect(queued).toContain('search.focus();');
  });
});
