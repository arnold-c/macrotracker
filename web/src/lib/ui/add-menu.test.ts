import { expect, it } from 'vitest';
import source from './AddMenu.svelte?raw';
import { dismissOnOutsidePress } from './add-menu';
import palette from './CommandPalette.svelte?raw';
import customFood from '../../routes/custom-food/+page.svelte?raw';
import diary from '../../routes/diary/+page.svelte?raw';
import nav from './NavMenu.svelte?raw';
// The browser project's types omit Node; Vitest provides this test-only API.
// @ts-expect-error Node type declarations are not installed in this project.
import { readFileSync } from 'node:fs';

const styles = readFileSync(new URL('../../app.css', import.meta.url), 'utf8');

it('raises the open mobile hour menu above later empty-hour headers', () => {
  const mobile = styles.slice(
    styles.indexOf('@media (max-width: 899.98px) {', styles.indexOf('.diary-page')),
  );
  const header = mobile.match(
    /\.hour-block\.empty-hour > \.hour-header\s*\{([^}]+)\}/,
  )?.[1];
  const openHeader = mobile.match(
    /\.hour-block > \.hour-header:has\(\.hour-add\[open\]\)\s*\{([^}]+)\}/,
  )?.[1];
  expect(openHeader).toContain('position: relative');
  const zIndex = (rule: string | undefined) =>
    Number(rule?.match(/z-index:\s*(\d+)/)?.[1]);
  expect(zIndex(openHeader)).toBeGreaterThan(zIndex(header));
  expect(source).toContain('class:hour-add={compact}');
});

it('opens the desktop menu downwards beside Add, at the top of the sidebar', () => {
  const desktop = styles.slice(styles.indexOf('@media (min-width: 900px) {'));
  const options = desktop.match(/\n  \.add-options \{([^}]+)\}/)?.[1];
  expect(options).toContain('top: 0');
  expect(options).toContain('bottom: auto');
  expect(options).toContain('max-height:');
  expect(nav).not.toContain('nav-spacer');
  // Add comes straight after the brand row, before the sections.
  expect(nav.indexOf('<AddMenu date={selectedDate} />')).toBeLessThan(
    nav.indexOf("href={dated('/diary')}"),
  );
  const base = styles.match(/\n\.add-options \{([^}]+)\}/)?.[1];
  expect(base).toContain('overflow-y: auto');
  expect(base).toContain('max-height:');
});

it('reorders the nav only on phones, so the desktop sidebar follows the markup', () => {
  const orderRules = [...styles.matchAll(/\.main-nav[^{]*\{[^}]*\border:/g)];
  expect(orderRules.length).toBeGreaterThan(0);
  for (const rule of orderRules) {
    const before = styles.slice(0, rule.index);
    const media = before.slice(before.lastIndexOf('@media'));
    expect(media.startsWith('@media (max-width: 899.98px) {')).toBe(true);
    // Still inside that block: no top-level rule closed it.
    expect(media).not.toMatch(/\n\}/);
  }
});

it('offers a label scan that opens the custom food camera at once', () => {
  expect(source).toContain("dated('/custom-food', { scan: 'label' })");
  expect(source).toMatch(/<ScanText[^>]*\/>Scan food\s+label/);
  expect(customFood).toContain(
    "if (params.get('scan') === 'label') void startCamera();",
  );
  expect(palette).toContain("['Scan food label', '/custom-food?scan=label']");
});

it('closes an open menu when the page behind it is tapped', () => {
  const option = {};
  const menu = (open: boolean) => ({
    open,
    contains: (node: Node | null) => node === option,
  });
  const outside = menu(true);
  dismissOnOutsidePress(outside, {} as EventTarget);
  expect(outside.open).toBe(false);
  const inside = menu(true);
  dismissOnOutsidePress(inside, option as EventTarget);
  expect(inside.open).toBe(true);
  expect(source).toContain(
    'onpointerdown={(event) => dismissOnOutsidePress(menu, event.target)}',
  );
  expect(source).toContain('bind:this={menu}');
});

it('uses the food-only menu in hour headers, leaving the main Add menu unrestricted', () => {
  expect(diary).toMatch(/<AddMenu[^>]*\bfoodOnly\b/);
  expect(nav).toContain('<AddMenu date={selectedDate} />');
  expect(source).toContain('foodOnly = false');
  const foodOnlySource = source.replace(
    /\{#if !foodOnly\}[\s\S]*?\{\/if\}/g,
    '',
  );
  expect(foodOnlySource).toContain("dated('/foods')");
  expect(foodOnlySource).toContain("dated('/scan')");
  expect(foodOnlySource).toContain("dated('/describe')");
  // Label scanning logs food, so hour menus offer it too.
  expect(foodOnlySource).toContain("dated('/custom-food', { scan: 'label' })");
  expect(foodOnlySource).not.toContain('href="/weight/new"');
  expect(foodOnlySource).not.toContain("dated('/custom-food')");
  expect(foodOnlySource).not.toContain('href="/recipe"');
});
