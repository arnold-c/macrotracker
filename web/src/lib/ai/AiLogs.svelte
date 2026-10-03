<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../api';
  interface Account {
    user_id: string;
    username: string;
  }
  interface LogFile {
    date: string;
    bytes: number;
  }
  let accounts = $state<Account[]>([]);
  let user = $state('');
  let files = $state<LogFile[]>([]);
  let content = $state('');
  let date = $state('');
  let task = $state('');
  let error = $state('');
  let busy = $state(false);
  let request = 0;
  let records = $derived(
    content
      .split('\n')
      .filter(Boolean)
      .map((line) => {
        try {
          return JSON.parse(line) as Record<string, unknown>;
        } catch {
          return { event: 'partial_record', body: line };
        }
      }),
  );
  let tasks = $derived(
    [
      ...new Set(records.map((record) => String(record.task || 'unknown'))),
    ].sort(),
  );
  let visible = $derived(
    records.filter((record) => !task || record.task === task),
  );
  const ownerQuery = () => (user ? `user_id=${encodeURIComponent(user)}` : '');

  async function load() {
    const current = ++request;
    busy = true;
    error = '';
    content = '';
    date = '';
    task = '';
    files = [];
    try {
      const found = await api<LogFile[]>(`/ai/logs?${ownerQuery()}`);
      if (current === request) files = found;
    } catch (cause) {
      if (current === request)
        error = cause instanceof Error ? cause.message : 'Could not list logs';
    } finally {
      if (current === request) busy = false;
    }
  }
  async function open(selected: string) {
    const current = ++request;
    busy = true;
    error = '';
    content = '';
    date = selected;
    task = '';
    try {
      const result = await api<{ content: string }>(
        `/ai/logs?${ownerQuery()}&date=${encodeURIComponent(selected)}`,
      );
      if (current === request) content = result.content;
    } catch (cause) {
      if (current === request)
        error = cause instanceof Error ? cause.message : 'Could not read log';
    } finally {
      if (current === request) busy = false;
    }
  }
  function download() {
    const url = URL.createObjectURL(
      new Blob([content], { type: 'application/x-ndjson' }),
    );
    const link = document.createElement('a');
    link.href = url;
    link.download = `ai-${user || 'general'}-${date}.jsonl`;
    link.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  onMount(() => {
    void api<Account[]>('/admin/accounts')
      .then((found) => (accounts = found))
      .catch(() => (error = 'Could not load account list'));
    void load();
  });
</script>

<section class="card" aria-label="AI log browser">
  <h2>AI logs by user and task</h2>
  <p>
    Detailed logs are produced only while debug logging is enabled.
    User-specific files contain requests, responses and validation outcomes
    across AI tasks, including background recipe reconstruction. General files
    contain unscoped setup calls. Logs can contain sensitive personal text.
  </p>
  <label
    >Log owner <select bind:value={user} onchange={load}>
      <option value="">General / setup</option>
      {#each accounts as account}<option value={account.user_id}
          >{account.username}</option
        >{/each}
    </select></label
  >
  <button type="button" class="quiet" onclick={load} disabled={busy}
    >Refresh files</button
  >
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if busy}<p role="status">Loading…</p>{/if}
  <ul>
    {#each files as file}<li>
        <button
          type="button"
          class="quiet"
          disabled={busy}
          onclick={() => open(file.date)}
          >{file.date} · {(file.bytes / 1024).toFixed(1)} KiB</button
        >
      </li>{/each}
  </ul>
  {#if !busy && !error && !files.length}<p>
      No recorded logs for this owner.
    </p>{/if}
  {#if content}
    <label
      >AI task <select bind:value={task}
        ><option value="">All tasks</option>{#each tasks as name}<option
            value={name}>{name}</option
          >{/each}</select
      ></label
    >
    <button type="button" class="quiet" onclick={download}
      >Download {date} JSONL</button
    >
    <div class="log-records">
      {#each visible as record}<pre>{JSON.stringify(
            record,
            null,
            2,
          )}</pre>{/each}
    </div>
  {/if}
</section>

<style>
  .log-records {
    max-height: 35rem;
    overflow: auto;
  }
  pre {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    border-bottom: 1px solid var(--hairline);
    padding: 0.75rem;
    font-size: 0.8rem;
  }
</style>
