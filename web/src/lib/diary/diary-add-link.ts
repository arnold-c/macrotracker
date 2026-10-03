/** Preserve the chosen logging time through scanner and custom-food handoffs. */
export function withDiaryTime(path: string, time: string): string {
  if (!time) return path;
  const [pathname, query = ''] = path.split('?');
  const params = new URLSearchParams(query);
  params.set('time', time);
  return `${pathname}?${params}`;
}
