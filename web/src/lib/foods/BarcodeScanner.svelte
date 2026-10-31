<script lang="ts">
  import { onMount } from 'svelte';
  import { readBarcodes, prepareZXingModule } from 'zxing-wasm/reader';
  import wasmUrl from 'zxing-wasm/reader/zxing_reader.wasm?url';

  /** `onScan` gets the first GTIN read, after the camera has stopped. */
  let {
    onScan,
    autostart = false,
  }: {
    onScan: (code: string) => void | Promise<void>;
    autostart?: boolean;
  } = $props();

  // Self-host the decoder: no CDN request or internet connection while scanning.
  let video: HTMLVideoElement;
  let stream: MediaStream | undefined;
  let timer: ReturnType<typeof setTimeout>;
  let active = $state(false);
  let error = $state('');
  let canvas: HTMLCanvasElement;
  let mounted = false;

  onMount(() => {
    mounted = true;
    prepareZXingModule({ overrides: { locateFile: () => wasmUrl } });
    canvas = document.createElement('canvas');
    if (autostart) void start();
    return () => {
      mounted = false;
      stop();
    };
  });

  function stop() {
    active = false;
    clearTimeout(timer);
    stream?.getTracks().forEach((track) => track.stop());
    stream = undefined;
    if (video) video.srcObject = null;
  }

  async function start() {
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
        stop();
        return;
      }
      video.srcObject = stream;
      await video.play();
      if (!mounted) {
        stop();
        return;
      }
      active = true;
      void scanFrame();
    } catch (cause) {
      stop();
      error = cause instanceof Error ? cause.message : 'Could not open camera';
    }
  }

  async function scanFrame() {
    if (!active) return;
    try {
      if (video.videoWidth && video.videoHeight) {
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
            stop();
            await onScan(code);
            return;
          }
        }
      }
    } catch (cause) {
      stop();
      error = cause instanceof Error ? cause.message : 'Barcode reader failed';
      return;
    }
    if (active) timer = setTimeout(() => void scanFrame(), 350);
  }
</script>

{#if error}<p role="alert" class="error">{error}</p>{/if}
<video bind:this={video} playsinline muted aria-label="Barcode camera preview"
></video>
{#if active}
  <button type="button" class="action" onclick={stop}>Stop camera</button>
{:else}
  <button type="button" class="action" onclick={start}>Start camera</button>
{/if}
