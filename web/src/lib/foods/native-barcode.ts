// Native barcode scanner offered by the Tauri app shell on Android and iOS
// (ADR 0011). The shell sets `__TRACKER_NATIVE__` before each page loads
// and, with `withGlobalTauri`, exposes `__TAURI__.core.invoke`. Browsers
// and the macOS app lack the flag and keep the zxing-wasm scanner.

type Invoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>;

export interface NativeShell {
  __TRACKER_NATIVE__?: { barcode?: boolean };
  __TAURI__?: { core?: { invoke?: Invoke } };
}

export interface NativeBarcodeScanner {
  /** Shows the camera behind the (transparent) page until a product
   * barcode is read. Resolves to undefined when cancelled. */
  scan(): Promise<string | undefined>;
  /** Ends a running scan; its `scan()` call then resolves to undefined. */
  cancel(): Promise<void>;
}

const PLUGIN = 'plugin:barcode-scanner';
// Retail symbologies, as in the web scanner. Android always adds QR codes,
// so non-GTIN reads are skipped rather than returned.
const FORMATS = ['EAN_13', 'EAN_8', 'UPC_A', 'UPC_E', 'ITF'];
const GTIN = /^\d{8,14}$/;
// The plugin rejects a cancelled scan with this message.
const CANCELLED = 'cancelled';

export function nativeBarcodeScanner(
  shell: NativeShell = globalThis as unknown as NativeShell,
): NativeBarcodeScanner | undefined {
  const invoke = shell.__TAURI__?.core?.invoke;
  if (shell.__TRACKER_NATIVE__?.barcode !== true || !invoke) return undefined;
  // Also covers a cancel that arrives before the camera opens.
  let cancelled = false;
  return {
    async scan() {
      cancelled = false;
      await ensureCamera(invoke);
      return readProduct(invoke, () => cancelled);
    },
    async cancel() {
      cancelled = true;
      await invoke(`${PLUGIN}|cancel`);
    },
  };
}

async function readProduct(
  invoke: Invoke,
  cancelled: () => boolean,
): Promise<string | undefined> {
  while (!cancelled()) {
    let scanned: unknown;
    try {
      scanned = await invoke(`${PLUGIN}|scan`, {
        windowed: true,
        formats: FORMATS,
      });
    } catch (cause) {
      if (cause === CANCELLED) return undefined;
      throw cause;
    }
    const content = (scanned as { content?: unknown } | null)?.content;
    if (typeof content === 'string' && GTIN.test(content)) return content;
  }
  return undefined;
}

async function ensureCamera(invoke: Invoke) {
  if ((await cameraPermission(invoke, 'check_permissions')) === 'granted')
    return;
  if ((await cameraPermission(invoke, 'request_permissions')) !== 'granted')
    throw new Error(
      'Camera access is off for this app. Allow it in the phone’s app settings.',
    );
}

async function cameraPermission(
  invoke: Invoke,
  command: 'check_permissions' | 'request_permissions',
): Promise<unknown> {
  const state = await invoke(`${PLUGIN}|${command}`);
  return (state as { camera?: unknown } | null)?.camera;
}
