<script lang="ts">
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import DiaryDateTime from '$lib/diary/DiaryDateTime.svelte';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { readBarcodes, prepareZXingModule } from 'zxing-wasm/reader';
  import wasmUrl from 'zxing-wasm/reader/zxing_reader.wasm?url';
  import { localDay } from '$lib/api';
  import { withReplacement } from '$lib/foods/food-replacement';
  let replaceId = $state('');

  // Self-host the decoder: no CDN request or internet connection while scanning.
  let date = $state('');
  let time = $state('');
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
    const params = new URLSearchParams(window.location.search);
    date = params.get('date') || localDay(new Date());
    time = params.get('time') || '';
    replaceId = params.get('replace') || '';
    canvas = document.createElement('canvas');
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
            await goto(
              withReplacement(
                `/foods?date=${date}&barcode=${encodeURIComponent(code)}`,
                replaceId,
                time,
              ),
            );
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

<svelte:head><title>Scan barcode · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Scan barcode" {date} />
  {#if !replaceId}<DiaryDateTime bind:date showTime={false} />{/if}
  <p>
    <a
      href={withReplacement(
        date ? `/foods?date=${date}` : '/foods',
        replaceId,
        time,
      )}>Search foods instead</a
    >
  </p>
  <p>
    Point the camera at a food's barcode. Scanning works on HTTPS or localhost.
  </p>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  <video bind:this={video} playsinline muted aria-label="Barcode camera preview"
  ></video>
  {#if active}
    <button class="action" onclick={stop}>Stop camera</button>
  {:else}
    <button class="action" onclick={start}>Start camera</button>
  {/if}
</main>
