<script lang="ts">
  import {
    Plus,
    Utensils,
    Scale,
    ScanBarcode,
    ScanText,
    Sparkles,
    PackagePlus,
    ChefHat,
  } from '@lucide/svelte';
  import ShortcutHint from './ShortcutHint.svelte';
  import { dismissOnOutsidePress } from './add-menu';
  let {
    date = '',
    time = '',
    label = 'Add items',
    compact = false,
    foodOnly = false,
  }: {
    date?: string;
    time?: string;
    label?: string;
    compact?: boolean;
    foodOnly?: boolean;
  } = $props();
  const dated = (path: string, extra: Record<string, string> = {}) => {
    const params = new URLSearchParams(extra);
    if (date) params.set('date', date);
    if (time) params.set('time', time);
    return params.size ? `${path}?${params}` : path;
  };
  let menu: HTMLDetailsElement;
</script>

<svelte:document
  onpointerdown={(event) => dismissOnOutsidePress(menu, event.target)}
/>
<details class="add-menu" class:hour-add={compact} bind:this={menu}>
  <summary class="icon-action" aria-label={label} title={label}>
    <Plus size={compact ? 16 : 22} strokeWidth={1.5} aria-hidden="true" />
    {#if !compact}<span class="icon-label" data-label="Add">Add</span>{/if}
  </summary>
  <div class="add-options">
    <a href={dated('/foods')}
      ><Utensils size={18} strokeWidth={1.5} aria-hidden="true" />Add food to
      diary{#if !compact}<ShortcutHint href="/foods" />{/if}</a
    >
    {#if !foodOnly}<a href="/weight/new"
        ><Scale size={18} strokeWidth={1.5} aria-hidden="true" />Add weigh-in<ShortcutHint
          href="/weight/new"
        /></a
      >{/if}
    <a href={dated('/scan')}
      ><ScanBarcode size={18} strokeWidth={1.5} aria-hidden="true" />Scan
      barcode{#if !compact}<ShortcutHint href="/scan" />{/if}</a
    >
    <!-- Opens the custom food editor with the label camera already starting. -->
    <a href={dated('/custom-food', { scan: 'label' })}
      ><ScanText size={18} strokeWidth={1.5} aria-hidden="true" />Scan food
      label{#if !compact}<ShortcutHint href="/custom-food?scan=label" />{/if}</a
    >
    <a href={dated('/describe')}
      ><Sparkles size={18} strokeWidth={1.5} aria-hidden="true" />Describe food{#if !compact}<ShortcutHint
          href="/describe"
        />{/if}</a
    >
    {#if !foodOnly}
      <a href={dated('/custom-food')}
        ><PackagePlus size={18} strokeWidth={1.5} aria-hidden="true" />Create
        custom food<ShortcutHint href="/custom-food" /></a
      >
      <a href="/recipe"
        ><ChefHat size={18} strokeWidth={1.5} aria-hidden="true" />Create recipe<ShortcutHint
          href="/recipe"
        /></a
      >
    {/if}
  </div>
</details>

<style>
  .hour-add {
    margin-left: auto;
    position: relative;
  }
  .hour-add summary {
    color: inherit;
    padding: 0.35rem;
    min-width: 2.75rem;
    min-height: 2.75rem;
  }
  .hour-add .add-options {
    color: var(--ink);
    top: 100%;
    bottom: auto;
    right: 0;
    left: auto;
    z-index: 10;
  }
  @media (max-width: 899.98px) {
    .hour-add {
      grid-column: 3;
      grid-row: 1;
    }
  }
</style>
