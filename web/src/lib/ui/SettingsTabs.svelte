<script lang="ts">
  import { authentication } from '../accounts/auth';
  let { current }: { current: string } = $props();
  const tabs = [
    { id: 'user', label: 'User' },
    { id: 'appearance', label: 'Appearance' },
    { id: 'app', label: 'App' },
    { id: 'tandoor', label: 'Tandoor' },
    { id: 'export', label: 'Export' },
    { id: 'import', label: 'Import' },
    { id: 'reset', label: 'Reset' },
  ];
</script>

<nav class="report-tabs" aria-label="Settings sections">
  {#each tabs as tab}
    <a
      href={`/settings/${tab.id}`}
      aria-current={current === tab.id ? 'page' : undefined}>{tab.label}</a
    >
  {/each}
  {#if $authentication.account?.is_admin}<a href="/admin">Administration</a
    >{/if}
</nav>
