type Menu = Pick<HTMLDetailsElement, 'open' | 'contains'>;

/** Close an open menu when a press lands outside it, e.g. a tap back on
 * the page behind a mobile Add menu. Presses inside it are left alone. */
export function dismissOnOutsidePress(menu: Menu, target: EventTarget | null) {
  if (menu.open && !menu.contains(target as Node | null)) menu.open = false;
}
