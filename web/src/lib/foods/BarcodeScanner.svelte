<script lang="ts">
  import { onMount } from 'svelte';
  import { readBarcodes, prepareZXingModule } from 'zxing-wasm/reader';
  import wasmUrl from 'zxing-wasm/reader/zxing_reader.wasm?url';
  import {
    nativeBarcodeScanner,
    type NativeBarcodeScanner,
  } from './native-barcode';

  /** Opens the camera on mount. `onScan` gets the first GTIN read, after
   * the camera has stopped. In the Android/iOS app the native scanner
   * replaces zxing-wasm (ADR 0011). */
  let {
    onScan,
  }: {
    onScan: (code: string) => void | Promise<void>;
  } = $props();

  // Self-host the decoder: no CDN request or internet connection while scanning.
  // Rendered only without the native scanner.
  let video: HTMLVideoElement | undefined = $state();
  let stream: MediaStream | undefined;
  let timer: ReturnType<typeof setTimeout>;
  let active = $state(false);
  let error = $state('');
  let canvas: HTMLCanvasElement;
  let mounted = false;
  const native = nativeBarcodeScanner();
  // The native preview sits behind the webview; see the styles below.
  const NATIVE_BACKDROP = 'native-scanning';

  onMount(() => {
    mounted = true;
    if (!native) {
      prepareZXingModule({ overrides: { locateFile: () => wasmUrl } });
      canvas = document.createElement('canvas');
    }
    void start();
    return () => {
      mounted = false;
      stop();
    };
  });

  $effect(() => {
    if (!native || !active) return;
    const root = document.documentElement;
    root.classList.add(NATIVE_BACKDROP);
    return () => root.classList.remove(NATIVE_BACKDROP);
  });

  const start = () => (native ? startNative(native) : startCamera());
  const stop = () => (native ? stopNative(native) : stopCamera());

  async function startNative(scanner: NativeBarcodeScanner) {
    error = '';
    active = true;
    try {
      const code = await scanner.scan();
      active = false;
      if (code && mounted) await onScan(code);
    } catch (cause) {
      active = false;
      error = failure(cause, 'Barcode scanner failed');
    }
  }

  function stopNative(scanner: NativeBarcodeScanner) {
    // Cancelling settles the pending scan, which clears `active`.
    if (active) void scanner.cancel().catch(() => undefined);
  }

  /** Plugin errors arrive as strings; browser errors as `Error`s. */
  function failure(cause: unknown, fallback: string) {
    if (cause instanceof Error) return cause.message;
    return typeof cause === 'string' && cause ? cause : fallback;
  }

  function stopCamera() {
    active = false;
    clearTimeout(timer);
    stream?.getTracks().forEach((track) => track.stop());
    stream = undefined;
    if (video) video.srcObject = null;
  }

  async function startCamera() {
    error = '';
    if (!navigator.mediaDevices?.getUserMedia) {
      error =
        'Camera access requires HTTPS (or localhost) and a supported browser.';
      return;
    }
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: false,
        video: { facingMode: { ideal: 'environment' }, width: { ideal: 1280 } },
      });
      if (!mounted || !video) {
        stopCamera();
        return;
      }
      video.srcObject = stream;
      await video.play();
      if (!mounted) {
        stopCamera();
        return;
      }
      active = true;
      void scanFrame();
    } catch (cause) {
      stopCamera();
      error = failure(cause, 'Could not open camera');
    }
  }

  async function scanFrame() {
    if (!active) return;
    try {
      if (video?.videoWidth && video.videoHeight) {
        const width = Math.min(video.videoWidth, 1280);
        canvas.width = width;
        canvas.height = Math.round(
          (width * video.videoHeight) / video.videoWidth,
        );
        const context = canvas.getContext('2d', { willReadFrequently: true });
        if (context) {
          context.drawImage(video, 0, 0, canvas.width, canvas.height);
          const matches = await readBarcodes(
            context.getImageData(0, 0, canvas.width, canvas.height),
            {
              formats: ['EANUPC', 'ITF14'],
              maxNumberOfSymbols: 1,
              tryHarder: true,
            },
          );
          const code = matches.find((match) =>
            /^\d{8,14}$/.test(match.text),
          )?.text;
          if (code && active) {
            stopCamera();
            await onScan(code);
            return;
          }
        }
      }
    } catch (cause) {
      stopCamera();
      error = failure(cause, 'Barcode reader failed');
      return;
    }
    if (active) timer = setTimeout(() => void scanFrame(), 350);
  }
</script>

{#if error}<p role="alert" class="error">{error}</p>{/if}
{#if native}
  {#if active}
    <div class="native-scan" role="dialog" aria-label="Barcode scanner">
      <div class="viewfinder" aria-hidden="true"></div>
      <p>Point the camera at a food's barcode.</p>
      <button type="button" class="action" onclick={stop}>Cancel</button>
    </div>
  {:else}
    <button type="button" class="action" onclick={start}>Scan barcode</button>
  {/if}
{:else}
  <video bind:this={video} playsinline muted aria-label="Barcode camera preview"
  ></video>
  {#if active}
    <button type="button" class="action" onclick={stop}>Stop camera</button>
  {:else}
    <button type="button" class="action" onclick={start}>Start camera</button>
  {/if}
{/if}

<style>
  /* While the native scanner runs, its camera preview is behind a
     transparent webview: hide the page and show only this overlay. */
  :global(html.native-scanning),
  :global(html.native-scanning body) {
    background: transparent;
  }
  :global(html.native-scanning body *),
  :global(html.native-scanning body::before) {
    visibility: hidden;
  }
  .native-scan,
  .native-scan * {
    visibility: visible;
  }
  .native-scan {
    position: fixed;
    inset: 0;
    z-index: 1000;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1.5rem;
    padding: 1rem 1rem calc(2rem + env(safe-area-inset-bottom));
  }
  .viewfinder {
    width: min(80vw, 22rem);
    aspect-ratio: 2;
    border: 3px solid #fff;
    border-radius: 0.75rem;
    box-shadow: 0 0 0 100vmax rgb(0 0 0 / 0.35);
  }
  .native-scan p {
    margin: 0;
    color: #fff;
    text-shadow: 0 1px 3px #000;
  }
</style>
