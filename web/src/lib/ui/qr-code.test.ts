import { expect, it } from 'vitest';
import { prepareZXingModule, writeBarcode } from 'zxing-wasm/writer';
import { scalable } from './qr-code';

// The web project has no Node type declarations; a non-literal import is
// untyped, so the type check accepts it.
const NODE_FS = 'node:fs';

it("makes the writer's real QR code SVG scalable", async () => {
  const { readFileSync } = await import(/* @vite-ignore */ NODE_FS);
  const wasm = readFileSync(
    new URL(
      '../../../node_modules/zxing-wasm/dist/writer/zxing_writer.wasm',
      import.meta.url,
    ),
  );
  await prepareZXingModule({
    overrides: { wasmBinary: wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength) },
    fireImmediately: true,
  });
  const { svg, error } = await writeBarcode('https://tracker.test', {
    format: 'QRCode',
  });
  expect(error).toBe('');
  const scaled = scalable(svg);
  expect(scaled.startsWith('<svg')).toBe(true);
  expect(scaled.match(/<svg\b[^>]*>/)?.[0]).toMatch(
    /\sviewBox="0 0 [\d.]+ [\d.]+"/,
  );
});

it('adds a viewBox matching the pixel size so CSS can scale the drawing', () => {
  const svg =
    '<svg width="58" height="58" version="1.1" xmlns="http://www.w3.org/2000/svg"><path d="M0 0h2v2H0z"/></svg>';
  expect(scalable(svg)).toBe(
    '<svg viewBox="0 0 58 58" width="58" height="58" version="1.1" xmlns="http://www.w3.org/2000/svg"><path d="M0 0h2v2H0z"/></svg>',
  );
});

it('drops the XML prolog, which does not belong inside HTML', () => {
  const svg =
    '<?xml version="1.0" standalone="no"?>\n<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "x.dtd">\n<svg viewBox="0 0 2 2"></svg>';
  expect(scalable(svg)).toBe('<svg viewBox="0 0 2 2"></svg>');
});

it('leaves an SVG without a size unchanged apart from the prolog', () => {
  const unsized = '<svg xmlns="http://www.w3.org/2000/svg"></svg>';
  expect(scalable(unsized)).toBe(unsized);
});

it('reads the size from the svg element, not from shapes inside it', () => {
  const svg =
    '<svg height="40" width="30"><rect x="0" y="0" width="5" height="5"/></svg>';
  expect(scalable(svg)).toContain(
    '<svg viewBox="0 0 30 40" height="40" width="30">',
  );
});
