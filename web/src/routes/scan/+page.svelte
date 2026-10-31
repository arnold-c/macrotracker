<script lang="ts">
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import DiaryDateTime from '$lib/diary/DiaryDateTime.svelte';
  import BarcodeScanner from '$lib/foods/BarcodeScanner.svelte';
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { localDay } from '$lib/api';
  import { withReplacement } from '$lib/foods/food-replacement';
  let replaceId = $state('');
  let date = $state('');
  let time = $state('');

  onMount(() => {
    const params = new URLSearchParams(window.location.search);
    date = params.get('date') || localDay(new Date());
    time = params.get('time') || '';
    replaceId = params.get('replace') || '';
  });

  async function scanned(code: string) {
    await goto(
      withReplacement(
        `/foods?date=${date}&barcode=${encodeURIComponent(code)}`,
        replaceId,
        time,
      ),
    );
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
  <BarcodeScanner onScan={scanned} />
</main>
