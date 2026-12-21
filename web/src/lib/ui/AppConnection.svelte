<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { CHANGE_SERVER_URL, canChangeServer } from './native-shell';
  import { qrCodeSvg } from './qr-code';

  /** Connects the Android and macOS apps to this server (ADR 0013): the
   * app's setup page scans this QR code or takes the typed address. */
  const origin = page.url.origin;
  const inApp = canChangeServer();
  let qr = $state('');
  let error = $state('');

  onMount(() => {
    qrCodeSvg(origin).then(
      (svg) => (qr = svg),
      (cause) =>
        (error = cause instanceof Error ? cause.message : 'No QR code'),
    );
  });
</script>

<section class="card" aria-label="App connection">
  <h2>App</h2>
  <p>
    The Macro Tracker app for Android and macOS opens this server. On the
    app’s setup page, scan this QR code or enter the address below.
  </p>
  <p class="address"><code>{origin}</code></p>
  {#if qr}
    <!-- Generated locally by zxing-wasm from this server's origin. -->
    <div class="qr" role="img" aria-label={`QR code for ${origin}`}>
      {@html qr}
    </div>
  {:else if error}
    <p role="alert" class="error">Could not draw the QR code: {error}</p>
  {/if}
  {#if inApp}
    <p>This app is connected to the server above.</p>
    <a class="action" href={CHANGE_SERVER_URL}>Change server</a>
  {/if}
</section>

<style>
  .address code {
    font-size: 1.05rem;
    overflow-wrap: anywhere;
  }
  /* Dark on white in both themes, so cameras read it reliably. */
  .qr {
    width: min(16rem, 100%);
    margin: 0.5rem 0 1rem;
    padding: 0.5rem;
    border-radius: var(--radius-sm);
    background: #fff;
    color: #000;
  }
  .qr :global(svg) {
    display: block;
    width: 100%;
    height: auto;
    shape-rendering: crispEdges;
  }
</style>
