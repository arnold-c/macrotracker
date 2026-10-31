import { expect, it } from 'vitest';
import recipe from '../../routes/recipe/+page.svelte?raw';
import scan from '../../routes/scan/+page.svelte?raw';
import scanner from '../foods/BarcodeScanner.svelte?raw';
import foods from '../../routes/foods/+page.svelte?raw';
import customFood from '../../routes/custom-food/+page.svelte?raw';

it('shares one camera scanner between the diary scan page and recipes', () => {
  expect(scan).toContain('<BarcodeScanner onScan={scanned} />');
  expect(recipe).toContain('<BarcodeScanner onScan={addScanned} />');
  expect(recipe).not.toContain('zxing-wasm');
});

it('opens the barcode and label cameras without a further tap', () => {
  const mount = scanner.slice(scanner.indexOf('onMount('));
  expect(mount.slice(0, mount.indexOf('return'))).toContain('void start();');
  expect(scanner).not.toContain('autostart');
  expect(foods).toContain('`/custom-food?date=${date}&scan=label`');
  expect(customFood).toContain(
    "if (params.get('scan') === 'label') void startCamera();",
  );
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
