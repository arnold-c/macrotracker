import { describe, expect, it } from 'vitest';
import { iconColour, iconPng } from './icon';
import { ICON_SIZES, iconPath, iconSize, manifest } from './manifest';

describe('manifest', () => {
  it('meets Chromium installability requirements', () => {
    expect(manifest.name).toBeTruthy();
    expect(manifest.display).toBe('standalone');
    expect(manifest.start_url.startsWith(manifest.scope)).toBe(true);
    for (const size of ['192x192', '512x512']) {
      expect(
        manifest.icons
          .filter((icon) => icon.sizes === size)
          .map((i) => i.purpose),
      ).toEqual(['any', 'maskable']);
    }
  });
  it('only references generated icons', () => {
    const generated = ICON_SIZES.map(iconPath);
    expect(manifest.icons.every((icon) => generated.includes(icon.src))).toBe(
      true,
    );
  });
  it('parses only known icon sizes', () => {
    expect(iconSize('512')).toBe(512);
    expect(iconSize('100')).toBeUndefined();
    expect(iconSize('512.0')).toBeUndefined();
  });
});

describe('iconPng', () => {
  it('encodes a PNG with the requested dimensions', async () => {
    const png = await iconPng(192);
    const view = new DataView(png.buffer);
    expect([...png.subarray(0, 8)]).toEqual([
      0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a,
    ]);
    expect(new TextDecoder().decode(png.subarray(12, 16))).toBe('IHDR');
    expect([view.getUint32(16), view.getUint32(20)]).toEqual([192, 192]);
    expect(new TextDecoder().decode(png.subarray(-8, -4))).toBe('IEND');
  });
  it('fills the corners for maskable launchers and draws a centred glyph', () => {
    expect(iconColour(512, 0, 0)).toEqual([0xea, 0x58, 0x0c]);
    expect(iconColour(512, 255, 255)).toEqual([0x10, 0x13, 0x1a]);
    expect(iconColour(512, 256, 256 - 0.26 * 512)).toEqual([0xff, 0xff, 0xff]);
  });
});
