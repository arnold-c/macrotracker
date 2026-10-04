/** Preserve the chosen logging time through scanner and custom-food handoffs. */
export function withDiaryTime(path: string, time: string): string {
  if (!time) return path;
  const [pathname, query = ''] = path.split('?');
  const params = new URLSearchParams(query);
  params.set('time', time);
  return `${pathname}?${params}`;
}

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
