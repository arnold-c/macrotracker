import type { Provider } from './ai-routing';

export interface AiAttempt {
  provider: Provider;
  model: string;
  credential_id: string | null;
  fallback: boolean;
  outcome: 'succeeded' | 'failed' | 'skipped';
  reason: string | null;
  elapsed_ms: number;
  endpoint_override: boolean;
  http_status: number | null;
  returned_model: string | null;
  request_id: string | null;
  debug_call_id?: string | null;
  validation_error?: string | null;
  api?: 'generative' | 'decisions' | 'web_search' | null;
}
export interface AiTrace {
  task: string;
  attempts: AiAttempt[];
}
export interface ClassifierReport {
  food_id: string | null;
  status:
    | 'recommended'
    | 'abstained'
    | 'disabled'
    | 'no_candidates'
    | 'unavailable'
    | 'failed';
  trace: AiTrace | null;
}

export function classifierLabel(
  report: ClassifierReport | undefined,
  selectedId?: string,
): string {
  if (!report)
    return 'Classifier diagnostics unavailable. Reload after updating the server.';
  switch (report.status) {
    case 'recommended':
      return selectedId && selectedId !== report.food_id
        ? 'The classifier recommended another food; you selected a replacement.'
        : 'Food chosen by the decision classifier.';
    case 'abstained':
      return 'The classifier ran but abstained. Using ordinary database ranking.';
    case 'disabled':
      return 'Decision classifier disabled. No classifier request was sent.';
    case 'no_candidates':
      return 'No database candidates. No classifier request was sent.';
    case 'unavailable':
      return 'Decision classifier unavailable: no usable credentials. Using ordinary database ranking.';
    case 'failed':
      return 'Decision classifier failed. Using ordinary database ranking; inspect the attempts below.';
  }
}

export function traceLabel(trace: AiTrace): string {
  const success = trace.attempts.find(
    (attempt) => attempt.outcome === 'succeeded',
  );
  if (!success) return 'No successful model response';
  return `${success.provider} · ${success.returned_model || success.model}${success.fallback ? ' (fallback)' : ''}`;
}

export function failureTrace(details: unknown): AiTrace | null {
  if (!details || typeof details !== 'object' || !('parsing' in details))
    return null;
  const trace = details.parsing;
  if (
    !trace ||
    typeof trace !== 'object' ||
    !('task' in trace) ||
    typeof trace.task !== 'string' ||
    !('attempts' in trace) ||
    !Array.isArray(trace.attempts)
  )
    return null;
  const valid = trace.attempts.every(
    (attempt) =>
      attempt &&
      typeof attempt === 'object' &&
      typeof attempt.provider === 'string' &&
      typeof attempt.model === 'string' &&
      ['succeeded', 'failed', 'skipped'].includes(attempt.outcome) &&
      Number.isFinite(attempt.elapsed_ms) &&
      attempt.elapsed_ms >= 0,
  );
  return valid ? (trace as AiTrace) : null;
}

export function attemptReason(attempt: AiAttempt): string {
  if (attempt.outcome === 'succeeded') return 'Successful, validated response';
  if (attempt.http_status === 401 || attempt.http_status === 403)
    return 'Request rejected: authentication or access (also check proxy/network policy)';
  if (attempt.http_status === 429)
    return 'Endpoint rate limit or quota exceeded';
  const validation: Record<string, string> = {
    empty_unit:
      'Valid JSON, but a food unit was empty or missing; the proposal was rejected',
    empty_search: 'A food search name was empty',
    search_too_long: 'A food search name exceeded the limit',
    invalid_amount:
      'A food amount was missing, non-positive or outside the allowed range',
    unit_too_long: 'A food unit exceeded the limit',
    invalid_item_count: 'The model returned no foods or too many items',
    unknown_choice:
      'The decision was not one of the supplied catalogue options',
    unverified_source:
      'The conversion source or quote was not present in the provider’s web-search evidence',
    invalid_density:
      'The source mass/volume equivalence was invalid or implausible',
    invalid_mass: 'The converted serving mass was outside the allowed range',
    invalid_source_url: 'The conversion source URL was not a valid HTTPS link',
    invalid_source_excerpt:
      'The conversion source excerpt or measurement explanation was missing or too long',
  };
  if (attempt.validation_error && validation[attempt.validation_error])
    return validation[attempt.validation_error];
  const reasons: Record<string, string> = {
    invalid_model:
      'Provider rejected the model ID; verify its exact spelling and aliases in Settings → AI',
    unsupported_model_task:
      'Jev returns typed decisions, not text or images; no request sent for this task',
    unsupported_search_provider:
      'Web serving lookup requires an OpenRouter generative model; no request sent for this provider/model',
    provider_error: 'Provider reported an error in the response body',
    missing_credential: 'No unexpired token for this provider; no request sent',
    timeout: 'Request timed out',
    network_error: 'Could not reach endpoint',
    http_error: 'Endpoint returned an HTTP error',
    invalid_response: 'Unexpected provider response',
    invalid_json: 'Model returned invalid JSON',
    invalid_proposal: 'Model returned an invalid choice or proposal',
    invalid_input: 'Invalid input',
  };
  return reasons[attempt.reason || ''] || 'Request failed';
}
