<script lang="ts">
  import { api } from './api';
  import {
    aiTasks,
    aiProviders,
    withTaskProvider,
    normalizedRouting,
    modelWarning,
    type AiRoutingConfig,
    type ModelSelection,
    type Provider,
  } from './ai-routing';
  let {
    routing,
    keys,
    onSaved,
  }: {
    routing: AiRoutingConfig;
    keys: { id: string; provider: Provider; expires_on: string | null }[];
    onSaved: () => Promise<void>;
  } = $props();
  let draft = $state<AiRoutingConfig>({ tasks: {}, fallback: null });
  let busy = $state(false);
  let error = $state('');
  let message = $state('');
  let lastSaved = '';
  // Reloading credential metadata must not discard unsaved model edits.
  $effect(() => {
    const saved = $state.snapshot(routing);
    const serialized = JSON.stringify(saved);
    if (serialized !== lastSaved) {
      draft = structuredClone(saved);
      lastSaved = serialized;
    }
  });
  const rows = [...aiTasks, { id: 'fallback', label: 'Fallback AI model' }];
  function selection(task: string): ModelSelection | undefined | null {
    return task === 'fallback' ? draft.fallback : draft.tasks[task];
  }
  function hasCredential(provider: Provider) {
    const today = new Date().toISOString().slice(0, 10);
    return keys.some(
      (key) =>
        key.provider === provider &&
        (!key.expires_on || key.expires_on >= today),
    );
  }
  async function save() {
    busy = true;
    error = '';
    message = '';
    try {
      await api('/ai/routing', {
        method: 'PUT',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(normalizedRouting(draft)),
      });
      await onSaved();
      message = 'Task models and fallback saved independently of credentials.';
    } catch {
      error =
        'Could not save routing. Enter a valid model ID for each assigned task. OpenRouter IDs need the OpenRouter provider.';
    } finally {
      busy = false;
    }
  }
</script>

<section aria-label="AI task models">
  <h3>Models by task</h3>
  <p>
    Enter a provider and model ID for each task, including new models not listed
    anywhere else. You can save models before adding tokens. At request time,
    the server uses the active, unexpired token for that provider, or its newest
    unexpired token. Rotating or removing tokens does not change these model
    choices.
  </p>
  <p>
    Unassigned tasks use the active AI configuration above. The food classifier
    is off until assigned. For describe, the text-parsing model splits your
    description into items; each item is searched in the food database, then the
    decision classifier chooses from those catalogue options. You review the
    chosen foods and amounts before saving.
  </p>
  <p>
    Model IDs are not verified when saving. Provider rejections and proposal
    validation errors appear in the attempt reports. For OpenRouter Jev, use <code
      >~typesafe/jev-latest</code
    >
    (including the leading ~) or <code>typesafe/jev-1.13</code> for the food classifier;
    these use the typed Decisions API, not chat completions.
  </p>
  <p>
    Serving-size lookup is a separate, opt-in task for missing recipe
    measures—not recipe web-page parsing. Assign an OpenRouter generative model
    and reuse an existing OpenRouter token. The server enables its web-search
    plugin (Exa, up to three results); no extra search key or <code
      >:online</code
    > suffix is needed. Search and model calls may both incur charges. Other direct
    providers and Jev do not support this lookup yet. An unsupported fallback fails
    explicitly rather than guessing from memory.
  </p>
  <p>
    The fallback is tried once when a primary model is unavailable or returns an
    invalid proposal. It must support images if you want it to handle label or
    cookbook photos. It may incur another provider charge.
  </p>
  {#each rows as task (task.id)}
    {@const selected = selection(task.id)}
    {@const warning = modelWarning(task.id, selected)}
    <fieldset disabled={busy}>
      <legend>{task.label}</legend>
      <label
        >Provider <select
          value={selected?.provider || ''}
          onchange={(event) =>
            (draft = withTaskProvider(
              draft,
              task.id,
              event.currentTarget.value as Provider | '',
            ))}
        >
          <option value=""
            >{task.id === 'fallback'
              ? 'No fallback'
              : ['food_classifier', 'serving_lookup'].includes(task.id)
                ? 'Disabled'
                : 'Use active configuration'}</option
          >
          {#each aiProviders as provider (provider.id)}
            <option value={provider.id}>{provider.label}</option>
          {/each}
        </select></label
      >
      <label
        >Model ID <input
          value={selected?.model || ''}
          maxlength="120"
          placeholder="Enter any model ID supported by this provider"
          disabled={!selected}
          oninput={(event) => {
            if (selected) selected.model = event.currentTarget.value;
          }}
        /></label
      >
      {#if warning}<p class="error" role="status">{warning}</p>{/if}
      {#if selected && !hasCredential(selected.provider)}
        <p>
          <small
            >No unexpired token for this provider. You can save the model now;
            add a token before using it, or configure an available fallback.</small
          >
        </p>
      {/if}
    </fieldset>
  {/each}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  <button type="button" class="action" disabled={busy} onclick={save}
    >Save task models and fallback</button
  >
</section>
