export interface AiLoggingStatus {
  enabled: boolean;
  expires_at: string | null;
  file: string;
  stopped_reason: 'expired' | 'size_limit' | 'write_failed' | null;
}

export function loggingSummary(status: AiLoggingStatus): string {
  if (status.enabled) return 'Detailed AI payload logging is on.';
  switch (status.stopped_reason) {
    case 'expired':
      return 'Logging stopped automatically after one hour.';
    case 'size_limit':
      return 'Logging stopped at the 10 MiB session or daily-file limit. You can start a new session, but a full daily file must be removed or rotated on the server before logging can resume today.';
    case 'write_failed':
      return 'Logging stopped because the server could not write the log file. Check the directory and permissions.';
    default:
      return 'Detailed AI payload logging is off.';
  }
}
