import { expect, it } from 'vitest';
import html from '../../app.html?raw';

it('preserves user-controlled zoom while preventing focus zoom through control sizing', () => {
  // Never solve focus zoom by restricting viewport accessibility.
  expect(html).not.toContain('user-scalable=no');
  expect(html).not.toContain('maximum-scale=1');
  expect(html).toContain('width=device-width');
});
