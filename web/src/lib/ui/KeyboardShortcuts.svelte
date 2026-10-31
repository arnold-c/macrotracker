<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { localDay } from '$lib/api';
  import CommandPalette from './CommandPalette.svelte';
  import ShortcutHelp from './ShortcutHelp.svelte';
  import { helpKey, ignoresShortcuts, matchShortcut } from './shortcuts';

  let palette: CommandPalette;
  let help: ShortcutHelp;
  // Keys pressed so far in a sequence such as G then D.
  const sequenceTimeoutMs = 1500;
  let pending: string[] = [];
  let pendingTimer: ReturnType<typeof setTimeout> | undefined;
  function clearPending() {
    clearTimeout(pendingTimer);
    pending = [];
  }

  export function showHelp() {
    help.open();
  }

  function keydown(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k' && !event.isComposing) {
      event.preventDefault();
      palette.toggle();
      return;
    }
    if (event.metaKey || event.ctrlKey || ignoresShortcuts(event) || document.querySelector('dialog[open], [role="dialog"]')) return;
    if (event.key === helpKey) {
      clearPending();
      event.preventDefault();
      help.open();
      return;
    }
    const pressed = [...pending, event.key];
    clearPending();
    const match = matchShortcut(pressed, page.url.pathname, page.url.searchParams.get('date') || localDay(new Date()));
    if (!match) return;
    event.preventDefault();
    if (match === 'pending') {
      pending = pressed;
      pendingTimer = setTimeout(clearPending, sequenceTimeoutMs);
    } else void goto(match.href);
  }
</script>

<!-- Capture first so a completed or pending sequence (e.g. G then T) is not
     also handled by page-level shortcuts such as the charts' T and 1–7. -->
<svelte:window onkeydowncapture={keydown} />
<CommandPalette bind:this={palette} onShowShortcuts={() => help.open()} />
<ShortcutHelp bind:this={help} />
