<script lang="ts">
  import { onMount } from 'svelte';
  import { api, json } from '../api';
  import EditDeleteAction from '../ui/EditDeleteAction.svelte';
  import AiRouting from './AiRouting.svelte';
  import AiLogging from './AiLogging.svelte';
  import type { AiRoutingConfig, Provider } from './ai-routing';

  interface AiKey {
    id: string;
    provider: Provider;
    created_at: string;
    last_used: string | null;
    expires_on: string | null;
  }
  interface AiStatus {
    keys: AiKey[];
    active_id: string | null;
    model: string;
    persistent: boolean;
    routing: AiRoutingConfig;
  }
  const defaultModels: Record<Provider, string> = {
    openai: 'gpt-4o-mini',
    openrouter: 'deepseek/deepseek-v4.1-flash',
    anthropic: 'claude-3-5-haiku-latest',
    gemini: 'gemini-2.0-flash',
  };
  let aiKey = $state('');
  let aiProvider = $state<Provider>('openai');
  let aiExpiry = $state('');
  let aiStatus = $state<AiStatus>({
    keys: [],
    active_id: null,
    model: 'gpt-4o-mini',
    persistent: false,
    routing: { tasks: {}, fallback: null },
  });
  let selectedKey = $state('');
  let selectedProvider = $state<Provider>('openai');
  let selectedModel = $state('gpt-4o-mini');
  let credentialsForProvider = $derived(
    aiStatus.keys.filter((key) => key.provider === selectedProvider),
  );
  let activeCredential = $derived(
    aiStatus.keys.find((key) => key.id === aiStatus.active_id),
  );
  let aiBusy = $state(false);
  let aiError = $state('');
  let aiMessage = $state('');
  async function loadAiStatus() {
    try {
      aiStatus = await api<AiStatus>('/ai/keys');
      selectedKey = aiStatus.active_id || '';
      selectedProvider =
        activeCredential?.provider || aiStatus.keys[0]?.provider || 'openai';
      selectedModel = aiStatus.model;
    } catch {
      aiError = 'Could not load AI credentials.';
    }
  }

  onMount(() => { void loadAiStatus(); });

  async function saveAiKey(event: SubmitEvent) {
    event.preventDefault();
    aiBusy = true;
    aiError = '';
    aiMessage = '';
    try {
      await api<AiStatus>('/ai/keys', {
        method: 'POST',
        ...json({
          provider: aiProvider,
          key: aiKey,
          expires_on: aiExpiry || null,
        }),
      });
      aiKey = '';
      aiExpiry = '';
      await loadAiStatus();
      aiMessage = aiStatus.persistent
        ? 'Credential saved in the encrypted vault.'
        : 'Credential saved until the server restarts.';
    } catch {
      aiError = 'Could not save credential. Check the expiry date.';
    } finally {
      aiBusy = false;
    }
  }

  function chooseProvider(provider: Provider) {
    selectedProvider = provider;
    selectedKey =
      aiStatus.keys.find((key) => key.provider === provider)?.id || '';
    selectedModel = defaultModels[provider];
  }

  function chooseKey(id: string) {
    selectedKey = id;
    if (id === aiStatus.active_id) selectedModel = aiStatus.model;
  }

  async function saveSelection() {
    if (!selectedKey) {
      aiError = 'Add a credential for this provider first.';
      return;
    }
    if (selectedProvider !== 'openrouter' && selectedModel.includes('/')) {
      aiError =
        'Models such as google/gemini-3.1-flash-lite are OpenRouter IDs. Select an OpenRouter credential and token.';
      return;
    }
    aiBusy = true;
    aiError = '';
    aiMessage = '';
    try {
      await api<AiStatus>('/ai/selection', {
        method: 'PUT',
        ...json({ id: selectedKey, model: selectedModel }),
      });
      await loadAiStatus();
      aiMessage = 'Active provider, token and model updated.';
    } catch {
      aiError = 'Could not activate this credential. It may have expired.';
    } finally {
      aiBusy = false;
    }
  }

  async function removeAiKey(id: string) {
    if (!confirm('Remove this AI credential?')) return;
    aiBusy = true;
    aiError = '';
    aiMessage = '';
    try {
      await api<void>(`/ai/keys/${id}`, { method: 'DELETE' });
      await loadAiStatus();
      aiMessage = 'Credential removed.';
    } catch {
      aiError = 'Could not remove credential.';
    } finally {
      aiBusy = false;
    }
  }

</script>

    <section class="card" aria-label="AI credentials">
      <h2>Administrator · AI credentials and task models</h2>
      <p>
        {aiStatus.persistent
          ? 'Credentials and selection are saved in an encrypted vault and survive restarts.'
          : 'Website-added credentials are held in memory only and forgotten on restart. Tokens injected at startup by Proton Pass CLI are reloaded on each restart. Configure a server-side vault key to persist website-added credentials.'}
        Keys are never included in backups or returned by the server. Only the administrator
        can manage them.
      </p>
      {#if aiError}<p class="error" role="alert">{aiError}</p>{/if}
      {#if aiMessage}<p role="status">{aiMessage}</p>{/if}
      <form onsubmit={saveAiKey} autocomplete="off">
        <label
          >Provider <select bind:value={aiProvider}>
            <option value="openai">OpenAI</option><option value="openrouter"
              >OpenRouter</option
            >
            <option value="anthropic">Anthropic</option><option value="gemini"
              >Google Gemini</option
            >
          </select></label
        >
        <label
          >API token <input
            type="password"
            name="ai-key"
            autocomplete="off"
            required
            bind:value={aiKey}
          /></label
        >
        <label
          >Expiry date (optional, UTC) <input
            type="date"
            bind:value={aiExpiry}
          /></label
        >
        <button class="action" type="submit" disabled={aiBusy || !aiKey.trim()}
          >Add credential</button
        >
      </form>
      <h3>Active AI configuration</h3>
      <p>
        Currently using: {activeCredential
          ? `${activeCredential.provider} · ${aiStatus.model}`
          : 'None'}
      </p>
      <label
        >Provider to use <select
          value={selectedProvider}
          onchange={(event) =>
            chooseProvider(event.currentTarget.value as Provider)}
        >
          <option value="openai">OpenAI</option><option value="openrouter"
            >OpenRouter</option
          >
          <option value="anthropic">Anthropic</option><option value="gemini"
            >Google Gemini</option
          >
        </select></label
      >
      <label
        >Token to use <select
          value={selectedKey}
          onchange={(event) => chooseKey(event.currentTarget.value)}
          disabled={!credentialsForProvider.length}
        >
          {#if !credentialsForProvider.length}<option value=""
              >No tokens for this provider</option
            >{/if}
          {#each credentialsForProvider as key (key.id)}
            <option value={key.id}
              >Created {new Date(
                key.created_at,
              ).toLocaleString()}{key.expires_on
                ? ` · expires ${key.expires_on}`
                : ''}</option
            >
          {/each}
        </select></label
      >
      <label
        >Model to use <input
          bind:value={selectedModel}
          required
          maxlength="120"
        /></label
      >
      <button
        class="action"
        disabled={aiBusy || !selectedKey || !selectedModel.trim()}
        onclick={saveSelection}>Activate provider, token and model</button
      >
      <p>
        OpenRouter model IDs (for example <code
          >google/gemini-3.1-flash-lite</code
        >) need an OpenRouter token, not an OpenAI token.
      </p>
      <h3>Saved credentials</h3>
      <AiRouting
        routing={aiStatus.routing}
        keys={aiStatus.keys}
        onSaved={loadAiStatus}
      />

      {#if aiStatus.keys.length}
        <div class="table-scroll">
          <table>
            <thead
              ><tr
                ><th>Provider</th><th>Created</th><th>Last used</th><th
                  >Expires</th
                ><th></th></tr
              ></thead
            >
            <tbody
              >{#each aiStatus.keys as key (key.id)}
                <tr>
                  <td
                    >{key.provider}{aiStatus.active_id === key.id
                      ? ' (active)'
                      : ''}</td
                  >
                  <td>{new Date(key.created_at).toLocaleString()}</td>
                  <td
                    >{key.last_used
                      ? new Date(key.last_used).toLocaleString()
                      : 'Never'}</td
                  >
                  <td>{key.expires_on || '—'}</td>
                  <td
                    ><EditDeleteAction
                      kind="delete"
                      ariaLabel={`Remove ${key.provider} credential`}
                      disabled={aiBusy}
                      onclick={() => removeAiKey(key.id)}
                    /></td
                  >
                </tr>
              {/each}</tbody
            >
          </table>
        </div>
      {:else}<p>No credentials added yet.</p>{/if}
    </section>
    <AiLogging />

<style>
  .table-scroll {
    overflow-x: auto;
    max-height: 28rem;
    overflow-y: auto;
  }
  table {
    border-collapse: collapse;
    width: 100%;
  }
  td,
  th {
    padding: 0.3rem;
    border-bottom: 1px solid #aaa5;
    text-align: left;
  }
  td input {
    min-width: 5rem;
    max-width: 11rem;
  }
</style>
