<script lang="ts">
  import { onMount } from 'svelte';
  import AiLogs from './AiLogs.svelte';
  import { api } from './api';
  import { loggingSummary, type AiLoggingStatus } from './ai-logging';

  let status = $state<AiLoggingStatus | null>(null);
  let busy = $state(false);
  let error = $state('');
  let revision = 0;

  async function refresh() {
    if (busy) return;
    const requested = revision;
    try {
      const current = await api<AiLoggingStatus>('/ai/logging');
      if (requested === revision) {
        status = current;
        error = '';
      }
    } catch {
      if (requested === revision) error = 'Could not load AI logging status.';
    }
  }

  async function toggle(event: Event) {
    if (!status || busy) return;
    const input = event.currentTarget as HTMLInputElement;
    const enabled = input.checked;
    // Keep the displayed value authoritative, including on failed saves.
    input.checked = status.enabled;
    revision += 1;
    busy = true;
    error = '';
    try {
      status = await api<AiLoggingStatus>('/ai/logging', {
        method: 'PUT',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ enabled }),
      });
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Could not update AI payload logging.';
      // A lost response may still mean the server applied the change.
      status = null;
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void refresh();
    const timer = setInterval(() => {
      void refresh();
    }, 30_000);
    return () => clearInterval(timer);
  });
</script>

<section class="card" aria-label="AI payload logging">
  <h2>AI debug logging</h2>
  <p>
    Temporarily save detailed AI requests, responses and validation outcomes for
    all tasks. Food descriptions and diary history are sensitive; authentication
    values and image contents are redacted. Only the administrator can control
    this server-wide setting.
  </p>
  <label class="toggle">
    <input
      type="checkbox"
      checked={status?.enabled ?? false}
      disabled={busy || !status}
      onchange={toggle}
      aria-describedby="ai-logging-limits"
    />
    Enable detailed AI payload logging
  </label>
  <p id="ai-logging-limits">
    Changes apply immediately without restarting. Logging stops after one hour
    or at 10 MiB, and is off after every server restart. Each user and UTC day
    has a separate file; sessions on the same day append to that user's file.
  </p>
  {#if status}
    <p role="status">{loggingSummary(status)}</p>
    {#if status.enabled && status.expires_at}
      <p>
        Automatically stops at {new Date(status.expires_at).toLocaleString()}.
      </p>
    {/if}
    <p>
      Today's general/setup file on the server: <code>{status.file}</code>. User
      files are stored alongside it, with hashed owner IDs in filenames.
    </p>
  {:else if !error}<p role="status">Loading logging status…</p>{/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
    <button type="button" class="quiet" disabled={busy} onclick={refresh}
      >Refresh logging status</button
    >
  {/if}
  <p>
    Turning logging off does not delete existing files. Delete sensitive logs on
    the server when finished. Logs are excluded from database backups.
    Lightweight attempt metadata still appears in server stderr even when
    payload logging is off.
  </p>
</section>
<AiLogs />

<style>
  .toggle {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }
  .toggle input {
    width: auto;
  }
  code {
    overflow-wrap: anywhere;
  }
</style>
