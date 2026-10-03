<script lang="ts">
  let {
    date = $bindable(''),
    time = $bindable(''),
    showTime = true,
    disabled = false,
  }: {
    date: string;
    time?: string;
    showTime?: boolean;
    disabled?: boolean;
  } = $props();
</script>

<div class="diary-date-time" role="group" aria-label="Logging date and time">
  <label>Date <input type="date" required bind:value={date} {disabled} /></label
  >
  {#if showTime}<label
      >Time <input type="time" required bind:value={time} {disabled} /></label
    >{/if}
</div>

<style>
  .diary-date-time {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    margin-bottom: 1rem;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    min-width: 0;
  }
  input {
    margin: 0;
  }
</style>
