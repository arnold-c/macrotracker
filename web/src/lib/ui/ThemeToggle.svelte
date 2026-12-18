<script lang="ts">
  import { Moon, Sun } from '@lucide/svelte';
  import { activeTheme, oppositeTheme, setThemePreference } from './theme';

  let next = $derived(oppositeTheme($activeTheme));
  let label = $derived(`Switch to ${next} mode`);
</script>

<button
  type="button"
  class="icon-button theme-toggle"
  aria-label={label}
  title={label}
  onclick={() => setThemePreference(next)}
>
  {#if $activeTheme === 'dark'}
    <Sun size={19} strokeWidth={1.75} aria-hidden="true" />
  {:else}
    <Moon size={19} strokeWidth={1.75} aria-hidden="true" />
  {/if}
</button>
