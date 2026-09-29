<script lang="ts">
  import { api } from './api';
  import { aiTasks, type AiRoutingConfig, type ModelSelection } from './ai-routing';
  let { routing, keys, onSaved }: {
    routing: AiRoutingConfig;
    keys: { id: string; provider: string; expires_on: string | null }[];
    onSaved: () => Promise<void>;
  } = $props();
  let draft = $state<AiRoutingConfig>({ tasks: {}, fallback: null });
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  $effect(() => { draft = structuredClone($state.snapshot(routing)); });
  const rows = [...aiTasks, { id: 'fallback', label: 'Fallback AI model' }];
  function selection(task: string): ModelSelection | undefined | null {
    return task === 'fallback' ? draft.fallback : draft.tasks[task];
  }
  function choose(task: string, id: string) {
    const value = id ? { id, model: selection(task)?.model || '' } : null;
    if (task === 'fallback') draft.fallback = value;
    else if (value) draft.tasks[task] = value;
    else delete draft.tasks[task];
  }
  async function save() {
    busy = true; error = ''; message = '';
    try {
      await api('/ai/routing', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify(draft) });
      await onSaved();
      message = 'Task models and fallback saved.';
    } catch { error = 'Could not save routing. Check model IDs, credentials and expiry dates. The classifier requires OpenRouter.'; }
    finally { busy = false; }
  }
</script>

<section aria-label="AI task models">
  <h3>Models by task</h3>
  <p>Choose a credential and model for each task. Unassigned tasks use the active AI configuration above. The food classifier is off until assigned; enter the exact OpenRouter model ID you want to use.</p>
  <p>The fallback is tried once when a primary model fails or returns an invalid proposal. It must support images if you want it to handle label or cookbook photos. It may incur another provider charge.</p>
  {#each rows as task (task.id)}
    {@const selected = selection(task.id)}
    <fieldset disabled={busy}>
      <legend>{task.label}</legend>
      <label>Credential <select value={selected?.id || ''} onchange={(event) => choose(task.id, event.currentTarget.value)}>
        <option value="">{task.id === 'fallback' ? 'No fallback' : task.id === 'food_classifier' ? 'Disabled' : 'Use active configuration'}</option>
        {#each keys.filter((key) => task.id !== 'food_classifier' || key.provider === 'openrouter') as key (key.id)}
          <option value={key.id}>{key.provider} · token {key.id}{key.expires_on ? ` · expires ${key.expires_on}` : ''}</option>
        {/each}
      </select></label>
      {#if selected}
        <label>Model ID <input value={selected.model} maxlength="120" placeholder="Exact provider model ID"
          oninput={(event) => selected.model = event.currentTarget.value} /></label>
      {/if}
    </fieldset>
  {/each}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  <button type="button" class="action" disabled={busy} onclick={save}>Save task models and fallback</button>
</section>
