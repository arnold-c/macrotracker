/** Carry explicit replacement intent through search and scanner routes. */
export function withReplacement(path: string, entryId: string): string {
  if (!entryId) return path;
  const separator = path.includes('?') ? '&' : '?';
  return `${path}${separator}replace=${encodeURIComponent(entryId)}`;
}
