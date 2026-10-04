<script lang="ts">
  import { traceLabel, attemptReason, type AiTrace } from './ai-diagnostics';
  let { trace, label = 'AI attempts' }: { trace: AiTrace; label?: string } =
    $props();
</script>

<details class="ai-trace">
  <summary>{label}: {traceLabel(trace)}</summary>
  {#if !trace.attempts.length}<p>No model was available for this task.</p>{/if}
  <ol>
    {#each trace.attempts as attempt}
      <li>
        <strong
          >{attempt.fallback ? 'Fallback' : 'Primary'} · {attempt.provider} · {attempt.model}</strong
        >
        <p>
          {attemptReason(attempt)}{attempt.http_status
            ? ` · HTTP ${attempt.http_status}`
            : ''} · {(attempt.elapsed_ms / 1000).toFixed(1)} s
        </p>
        {#if attempt.api}<p>
            API: {attempt.api === 'decisions'
              ? 'OpenRouter Decisions (typed choice)'
              : 'Generative model'}
          </p>{/if}
        {#if attempt.credential_id}<p>
            Credential: token {attempt.credential_id} (value never returned)
          </p>{/if}
        {#if attempt.returned_model}<p>
            Provider-reported model: <code>{attempt.returned_model}</code>
          </p>{/if}
        {#if attempt.request_id}<p>
            Provider request ID: <code>{attempt.request_id}</code>
          </p>{/if}
        {#if attempt.debug_call_id}<p>
            Detailed log call ID: <code>{attempt.debug_call_id}</code>
          </p>{/if}
        {#if attempt.endpoint_override}<p class="error">
            Custom endpoint override was used. This request was not sent to the
            provider's standard endpoint.
          </p>{/if}
      </li>
    {/each}
  </ol>
  <small
    >These are actual attempts, not just configured model names. A token's
    last-used timestamp alone does not prove success. Provider-reported IDs can
    be compared with your provider's activity records.</small
  >
</details>

<style>
  .ai-trace {
    margin: 0.75rem 0;
  }
  ol {
    padding-left: 1.5rem;
  }
  li {
    margin-bottom: 0.75rem;
  }
  p {
    margin: 0.3rem 0;
  }
  code {
    overflow-wrap: anywhere;
  }
</style>
