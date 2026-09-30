<script lang="ts">
  let { label }: { label: string } = $props();
</script>

<p class="ai-working" role="status">
  <span class="dots" aria-hidden="true"><span></span><span></span><span></span></span>
  <span>{label}</span>
</p>

<style>
  .ai-working { display: flex; align-items: center; gap: .65rem; color: var(--ink); font-weight: 600; }
  .dots { display: inline-flex; align-items: center; gap: .25rem; height: 1rem; }
  .dots span { width: .55rem; height: .55rem; border-radius: 50%; background: currentColor; animation: pulse 1.2s linear infinite; }
  .dots span:nth-child(2) { animation-delay: .2s; }
  .dots span:nth-child(3) { animation-delay: .4s; }
  /* Samples of .75 + .5 sin(2πt), interpolated into a smooth wave. */
  @keyframes pulse {
    0%, 50%, 100% { transform: scale(.75); }
    12.5%, 37.5% { transform: scale(1.104); }
    25% { transform: scale(1.25); }
    62.5%, 87.5% { transform: scale(.396); }
    75% { transform: scale(.25); }
  }
  @media (prefers-reduced-motion: reduce) {
    .dots span { animation: none; transform: scale(.75); }
  }
</style>
