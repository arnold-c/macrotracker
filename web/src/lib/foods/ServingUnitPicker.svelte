<script lang="ts">
  let {
    value,
    options,
    caption,
    onChange,
  }: {
    value: string;
    options: readonly string[];
    caption: string;
    onChange: (value: string) => void;
  } = $props();

  const custom = '__custom__';
  let choice = $derived(options.includes(value) ? value : custom);
</script>

<label
  >{caption}
  <select
    value={choice}
    onchange={(event) =>
      onChange(
        event.currentTarget.value === custom ? '' : event.currentTarget.value,
      )}
  >
    {#each options as option}<option value={option}>{option}</option>{/each}
    <option value={custom}>Custom label…</option>
  </select>
</label>
{#if choice === custom}
  <label
    >Custom {caption.toLowerCase()}
    <input
      required
      placeholder="Enter a serving label"
      {value}
      oninput={(event) => onChange(event.currentTarget.value)}
    />
  </label>
{/if}
