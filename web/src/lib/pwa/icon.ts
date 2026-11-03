// App icons are rendered at build time so no binary assets live in the
// repository. The glyph stays inside the maskable safe zone (radius 0.4).
type Rgb = readonly [number, number, number];

const BACKGROUND: Rgb = [0x17, 0x25, 0x19];
const RING: Rgb = [0xf6, 0xf4, 0xef];
const DOT: Rgb = [0xa3, 0x7d, 0x22];
const RING_OUTER = 0.3;
const RING_INNER = 0.22;
const DOT_RADIUS = 0.09;

const clamp01 = (value: number) => Math.min(1, Math.max(0, value));
// Antialiased coverage of a disc edge at `radius` for a pixel at `distance`.
const disc = (radius: number, distance: number) =>
  clamp01(radius - distance + 0.5);
const mix = (from: Rgb, to: Rgb, amount: number): Rgb =>
  [0, 1, 2].map((i) =>
    Math.round(from[i] + (to[i] - from[i]) * amount),
  ) as unknown as Rgb;

export function iconColour(size: number, x: number, y: number): Rgb {
  const centre = size / 2;
  const distance = Math.hypot(x + 0.5 - centre, y + 0.5 - centre);
  const ring =
    disc(RING_OUTER * size, distance) - disc(RING_INNER * size, distance);
  const dot = disc(DOT_RADIUS * size, distance);
  return mix(mix(BACKGROUND, RING, ring), DOT, dot);
}

// Scanlines of RGB pixels, each prefixed with PNG filter type 0 (none).
function scanlines(size: number): Uint8Array<ArrayBuffer> {
  const stride = size * 3 + 1;
  const data = new Uint8Array(stride * size);
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      data.set(iconColour(size, x, y), y * stride + 1 + x * 3);
    }
  }
  return data;
}

const CRC_TABLE = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of bytes) crc = CRC_TABLE[(crc ^ byte) & 0xff] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type: string, body: Uint8Array): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(12 + body.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, body.length);
  out.set(new TextEncoder().encode(type), 4);
  out.set(body, 8);
  view.setUint32(8 + body.length, crc32(out.subarray(4, 8 + body.length)));
  return out;
}

async function zlib(
  data: Uint8Array<ArrayBuffer>,
): Promise<Uint8Array<ArrayBuffer>> {
  const stream = new Blob([data])
    .stream()
    .pipeThrough(new CompressionStream('deflate'));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

function concat(parts: Uint8Array[]): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(
    parts.reduce((total, part) => total + part.length, 0),
  );
  parts.reduce(
    (offset, part) => (out.set(part, offset), offset + part.length),
    0,
  );
  return out;
}

const SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

/** Square 8-bit RGB PNG of the app icon. */
export async function iconPng(size: number): Promise<Uint8Array<ArrayBuffer>> {
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, size);
  view.setUint32(4, size);
  header.set([8, 2, 0, 0, 0], 8);
  return concat([
    new Uint8Array(SIGNATURE),
    chunk('IHDR', header),
    chunk('IDAT', await zlib(scanlines(size))),
    chunk('IEND', new Uint8Array()),
  ]);
}
