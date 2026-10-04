// Tab-local drafts must not survive a switch to a different account. A pending
// marker causes a second cleanup after reload, discarding late old-page writes.
const key = 'tracker-private-owner';
let activeOwner: string | null = null;
export function privateOwner(): string | null {
  return activeOwner;
}
export async function preparePrivateOwner(
  owner: string,
  cleanup: () => Promise<void>,
  current: () => boolean = () => true,
): Promise<'ready' | 'reload' | 'stale'> {
  if (!current()) return 'stale';
  let previous: { owner: string; ready: boolean } | null = null;
  try {
    const stored = JSON.parse(sessionStorage.getItem(key) || 'null');
    if (typeof stored?.owner === 'string' && typeof stored?.ready === 'boolean')
      previous = stored;
  } catch {
    /* Storage may be disabled. In-memory identity still requires reload. */
  }
  const oldOwner = previous?.owner ?? activeOwner;
  if (previous?.ready && oldOwner === owner) {
    activeOwner = owner;
    return 'ready';
  }
  try {
    sessionStorage.clear();
  } catch {
    /* Disabled storage cannot expose persisted drafts. */
  }
  try {
    await cleanup();
  } catch {
    /* Photo reads also verify their recorded owner. */
  }
  if (!current()) return 'stale';
  const pendingInThisPage = previous?.ready === false && activeOwner !== null;
  const reload = (!!oldOwner && oldOwner !== owner) || pendingInThisPage;
  activeOwner = owner;
  try {
    sessionStorage.setItem(key, JSON.stringify({ owner, ready: !reload }));
  } catch {
    /* Best effort. */
  }
  return reload ? 'reload' : 'ready';
}
