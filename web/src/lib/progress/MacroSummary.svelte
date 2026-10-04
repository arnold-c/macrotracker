<script lang="ts">
  import { Flame, Drumstick, Wheat, Droplet } from '@lucide/svelte';
  let { values }: { values: Record<string, number | undefined> } = $props();
  const macros = [
    {
      key: 'energy',
      cls: 'energy',
      label: 'calories',
      unit: 'kcal',
      icon: Flame,
    },
    {
      key: 'protein',
      cls: 'protein',
      label: 'protein',
      unit: 'g',
      icon: Drumstick,
    },
    {
      key: 'carbohydrate',
      cls: 'carbs',
      label: 'carbs',
      unit: 'g',
      icon: Wheat,
    },
    { key: 'fat', cls: 'fat', label: 'fat', unit: 'g', icon: Droplet },
  ];
  const shown = (value: number | undefined) =>
    value === undefined || !Number.isFinite(value)
      ? '—'
      : String(Math.round(value));
</script>

<span class="chips">
  {#each macros as macro (macro.key)}
    <span class={`macro-chip ${macro.cls}`} title={macro.label}>
      <macro.icon size={14} strokeWidth={1.5} aria-hidden="true" />
      <b>{shown(values[macro.key])}</b>
      {macro.unit}<span class="sr-only"> {macro.label}</span>
    </span>
  {/each}
</span>
