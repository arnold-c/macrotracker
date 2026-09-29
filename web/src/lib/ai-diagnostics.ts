import type { Provider } from './ai-routing';

export interface AiAttempt {
  provider: Provider; model: string; credential_id: string | null; fallback: boolean;
  outcome: 'succeeded' | 'failed' | 'skipped'; reason: string | null;
  elapsed_ms: number; endpoint_override: boolean; http_status: number | null;
  returned_model: string | null; request_id: string | null; debug_call_id?: string | null;
}
export interface AiTrace { task: string; attempts: AiAttempt[] }
export interface ClassifierReport {
  food_id: string | null;
  status: 'recommended' | 'abstained' | 'disabled' | 'no_candidates' | 'unavailable' | 'failed';
  trace: AiTrace | null;
}

export function classifierLabel(report: ClassifierReport | undefined, selectedId?: string): string {
  if (!report) return 'Classifier diagnostics unavailable. Reload after updating the server.';
  switch (report.status) {
    case 'recommended': return selectedId && selectedId !== report.food_id
      ? 'The classifier recommended another food; you selected a replacement.' : 'Food chosen by the decision classifier.';
    case 'abstained': return 'The classifier ran but abstained. Using ordinary database ranking.';
    case 'disabled': return 'Decision classifier disabled. No classifier request was sent.';
    case 'no_candidates': return 'No database candidates. No classifier request was sent.';
    case 'unavailable': return 'Decision classifier unavailable: no usable credentials. Using ordinary database ranking.';
    case 'failed': return 'Decision classifier failed. Using ordinary database ranking; inspect the attempts below.';
  }
}

export function traceLabel(trace: AiTrace): string {
  const success = trace.attempts.find((attempt) => attempt.outcome === 'succeeded');
  if (!success) return 'No successful model response';
  return `${success.provider} · ${success.returned_model || success.model}${success.fallback ? ' (fallback)' : ''}`;
}

export function attemptReason(attempt: AiAttempt): string {
  if (attempt.outcome === 'succeeded') return 'Successful, validated response';
  if (attempt.http_status === 401 || attempt.http_status === 403) return 'Request rejected: authentication or access (also check proxy/network policy)';
  if (attempt.http_status === 429) return 'Endpoint rate limit or quota exceeded';
  const reasons: Record<string, string> = {
    missing_credential: 'No unexpired token for this provider; no request sent',
    timeout: 'Request timed out', network_error: 'Could not reach endpoint', http_error: 'Endpoint returned an HTTP error',
    invalid_response: 'Unexpected provider response', invalid_json: 'Model returned invalid JSON',
    invalid_proposal: 'Model returned an invalid choice or proposal', invalid_input: 'Invalid input'
  };
  return reasons[attempt.reason || ''] || 'Request failed';
}
