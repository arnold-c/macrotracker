<script lang="ts">
  import { Monitor, Moon, Sun } from '@lucide/svelte';
  import {
    setThemePreference,
    themePreference,
    type ThemePreference,
  } from './theme';

  const options: { value: ThemePreference; label: string; icon: typeof Sun }[] =
    [
      { value: 'light', label: 'Light', icon: Sun },
      { value: 'dark', label: 'Dark', icon: Moon },
      { value: 'system', label: 'System', icon: Monitor },
    ];
</script>

<section class="card" aria-label="Appearance">
  <h2>Appearance</h2>
  <div class="theme-options" role="radiogroup" aria-label="Colour theme">
    {#each options as option (option.value)}
      <label class:active={$themePreference === option.value}>
        <input
          type="radio"
          name="theme"
          value={option.value}
          checked={$themePreference === option.value}
          onchange={() => setThemePreference(option.value)}
        />
        <option.icon size={18} strokeWidth={1.75} aria-hidden="true" />
        {option.label}
      </label>
    {/each}
  </div>
  <small>Saved on this device. System follows your device’s setting.</small>
</section>

<style>
  .theme-options {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    padding: 0.25rem;
    margin-bottom: 0.5rem;
    border-radius: calc(var(--radius-sm) + 4px);
    background: var(--surface-2);
  }
  label {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.5rem 1rem;
    border-radius: var(--radius-sm);
    color: var(--ink-soft);
    cursor: pointer;
    transition:
      background-color var(--ease),
      color var(--ease);
  }
  label:hover {
    color: var(--ink);
  }
  label.active {
    background: var(--raised);
    color: var(--ink);
    font-weight: 600;
    box-shadow: var(--shadow-sm);
  }
  label:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .theme-options input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  small {
    display: block;
  }
</style>
