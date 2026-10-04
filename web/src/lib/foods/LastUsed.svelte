<script lang="ts">
  import { foodUsage, usageLabel } from './food-usage';
  let { foodId }: { foodId: string } = $props();
  let label = $state('');
  $effect(() => {
    const id = foodId;
    let active = true;
    label = 'Loading usage…';
    if (id)
      void foodUsage(id)
        .then((usage) => {
          if (active) label = usageLabel(usage);
        })
        .catch(() => {
          if (active) label = 'Usage unavailable';
        });
    else label = '';
    return () => {
      active = false;
    };
  });
</script>

{#if label}<small>{label}</small>{/if}
