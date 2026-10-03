import { withDiaryTime } from '../diary/diary-add-link';

/** Carry logging time and explicit replacement intent through search and scanner routes. */
export function withReplacement(
  path: string,
  entryId: string,
  time = '',
): string {
  path = withDiaryTime(path, time);
  if (!entryId) return path;
  const separator = path.includes('?') ? '&' : '?';
  return `${path}${separator}replace=${encodeURIComponent(entryId)}`;
}
