<script lang="ts">
  import type { PortionReference } from './serving-lookup';
  let { reference }: { reference: PortionReference } = $props();
</script>

<section aria-label="Original serving-size estimate">
  <h3>Original researched serving estimate</h3>
  <p>
    {reference.quantity}
    {reference.label} ≈ {Number(reference.grams.toFixed(3))} g
  </p>
  {#if reference.url.startsWith('https://')}
    <p>
      <a href={reference.url} target="_blank" rel="noopener noreferrer"
        >Conversion source</a
      >
    </p>
  {/if}
  <blockquote>{reference.quote}</blockquote>
  <p>{reference.note}</p>
  <p>
    <small
      >This is a sourced estimate, not a measurement of your food. Editing
      serving sizes does not rewrite this original reference.</small
    >
  </p>
</section>
