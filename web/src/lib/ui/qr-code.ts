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
  return svg;
}
