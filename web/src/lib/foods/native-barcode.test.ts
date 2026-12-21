import { describe, expect, it, vi } from 'vitest';
import { nativeBarcodeScanner } from './native-barcode';
import type { NativeShell } from '../ui/native-shell';

type Reply = unknown | { reject: unknown };

/** A fake shell whose invoke answers each command from a queue. */
function shell(replies: Record<string, Reply[]>, barcode = true) {
  const invoke = vi.fn(async (command: string) => {
    const reply =
      replies[command.replace('plugin:barcode-scanner|', '')]?.shift();
    if (reply && typeof reply === 'object' && 'reject' in reply)
      throw reply.reject;
    return reply;
  });
  const native: NativeShell = {
    __TRACKER_NATIVE__: { barcode },
    __TAURI__: { core: { invoke } },
  };
  return { native, invoke };
}

const granted = { camera: 'granted' };

describe('nativeBarcodeScanner', () => {
  it('is unavailable unless the shell advertises a barcode scanner', () => {
    expect(nativeBarcodeScanner({})).toBeUndefined();
    expect(nativeBarcodeScanner(shell({}, false).native)).toBeUndefined();
    expect(
      nativeBarcodeScanner({ __TRACKER_NATIVE__: { barcode: true } }),
    ).toBeUndefined();
    expect(nativeBarcodeScanner(shell({}).native)).toBeDefined();
  });

  it('scans retail formats behind the page and returns the GTIN', async () => {
    const { native, invoke } = shell({
      check_permissions: [granted],
      scan: [{ content: '0064100000052', format: 'EAN_13' }],
    });
    await expect(nativeBarcodeScanner(native)!.scan()).resolves.toBe(
      '0064100000052',
    );
    expect(invoke).toHaveBeenCalledWith('plugin:barcode-scanner|scan', {
      windowed: true,
      formats: ['EAN_13', 'EAN_8', 'UPC_A', 'UPC_E', 'ITF'],
    });
  });

  it('skips reads that are not product barcodes', async () => {
    const { native } = shell({
      check_permissions: [granted],
      scan: [
        { content: 'https://example.com' },
        { content: '0641-0000' },
        { content: '064100000052' },
      ],
    });
    await expect(nativeBarcodeScanner(native)!.scan()).resolves.toBe(
      '064100000052',
    );
  });

  it('requests camera permission before scanning', async () => {
    const { native, invoke } = shell({
      check_permissions: [{ camera: 'prompt' }],
      request_permissions: [granted],
      scan: [{ content: '12345670' }],
    });
    await expect(nativeBarcodeScanner(native)!.scan()).resolves.toBe(
      '12345670',
    );
    expect(invoke.mock.calls.map(([command]) => command)).toEqual([
      'plugin:barcode-scanner|check_permissions',
      'plugin:barcode-scanner|request_permissions',
      'plugin:barcode-scanner|scan',
    ]);
  });

  it('reports a denied camera permission without scanning', async () => {
    const { native, invoke } = shell({
      check_permissions: [{ camera: 'prompt' }],
      request_permissions: [{ camera: 'denied' }],
    });
    await expect(nativeBarcodeScanner(native)!.scan()).rejects.toThrow(
      /app settings/,
    );
    expect(invoke).not.toHaveBeenCalledWith(
      'plugin:barcode-scanner|scan',
      expect.anything(),
    );
  });

  it('resolves to undefined when cancelled and rethrows other failures', async () => {
    const cancelled = shell({
      check_permissions: [granted],
      scan: [{ reject: 'cancelled' }],
    });
    await expect(
      nativeBarcodeScanner(cancelled.native)!.scan(),
    ).resolves.toBeUndefined();

    const failed = shell({
      check_permissions: [granted],
      scan: [{ reject: 'camera unavailable' }],
    });
    await expect(nativeBarcodeScanner(failed.native)!.scan()).rejects.toBe(
      'camera unavailable',
    );
  });

  it('does not open the camera when cancelled during the permission check', async () => {
    let allow: (state: unknown) => void = () => undefined;
    const invoke = vi.fn(async (command: string) =>
      command.endsWith('|check_permissions')
        ? new Promise((resolve) => (allow = resolve))
        : undefined,
    );
    const scanner = nativeBarcodeScanner({
      __TRACKER_NATIVE__: { barcode: true },
      __TAURI__: { core: { invoke } },
    })!;
    const scanned = scanner.scan();
    await scanner.cancel();
    allow(granted);
    await expect(scanned).resolves.toBeUndefined();
    expect(invoke).not.toHaveBeenCalledWith(
      'plugin:barcode-scanner|scan',
      expect.anything(),
    );
  });

  it('cancels through the plugin', async () => {
    const { native, invoke } = shell({ cancel: [undefined] });
    await nativeBarcodeScanner(native)!.cancel();
    expect(invoke).toHaveBeenCalledWith('plugin:barcode-scanner|cancel');
  });
});
