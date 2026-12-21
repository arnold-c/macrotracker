// QR codes drawn with zxing-wasm's writer, self-hosted like the barcode
// reader so no CDN is needed.
import { prepareZXingModule, writeBarcode } from 'zxing-wasm/writer';
import wasmUrl from 'zxing-wasm/writer/zxing_writer.wasm?url';

let prepared = false;

/** An SVG QR code for `text`, with its quiet zone, sized by CSS. */
export async function qrCodeSvg(text: string): Promise<string> {
  if (!prepared) {
    prepareZXingModule({ overrides: { locateFile: () => wasmUrl } });
    prepared = true;
  }
  const { svg, error } = await writeBarcode(text, { format: 'QRCode' });
  if (error) throw new Error(error);
  return scalable(svg);
}

/** The writer draws QR codes with zint, whose SVG has a pixel width and
 * height but no viewBox, so CSS can resize the box but not the drawing.
 * Adds a viewBox matching that size, and drops the XML prolog, which
 * does not belong inside HTML. */
export function scalable(svg: string): string {
  const start = svg.indexOf('<svg');
  if (start < 0) return svg;
  const element = svg.slice(start);
  const open = element.match(/^<svg\b[^>]*>/)?.[0] ?? '';
  if (/\sviewBox=/.test(open)) return element;
  const width = open.match(/\swidth="([\d.]+)"/)?.[1];
  const height = open.match(/\sheight="([\d.]+)"/)?.[1];
  if (!width || !height) return element;
  return element.replace(
    '<svg',
    `<svg viewBox="0 0 ${width} ${height}"`,
  );
}
