import { expect, it } from 'vitest';
import recipe from '../../routes/recipe/+page.svelte?raw';
import scan from '../../routes/scan/+page.svelte?raw';
import scanner from '../foods/BarcodeScanner.svelte?raw';

it('shares one camera scanner between the diary scan page and recipes', () => {
  expect(scan).toContain('<BarcodeScanner onScan={scanned} />');
  expect(recipe).toContain('<BarcodeScanner onScan={addScanned} autostart />');
  expect(recipe).not.toContain('zxing-wasm');
});

it('never submits the recipe form from the scanner controls', () => {
  const buttons = scanner.match(/<button\b[^>]*>/g) ?? [];
  expect(buttons.length).toBeGreaterThan(0);
  for (const button of buttons) expect(button).toContain('type="button"');
});

it('adds the preferred barcode match and keeps the draft for unknown codes', () => {
  expect(recipe).toContain('preferredBarcodeMatch(matches)');
  expect(recipe).toContain('barcode={!!scannedBarcode}');
  // Creating a food for an unknown code must not navigate away from the draft.
  expect(recipe).toMatch(
    /href=\{`\/custom-food\?barcode=\$\{encodeURIComponent\(missingBarcode\)\}`\}\s*target="_blank"/,
  );
});
