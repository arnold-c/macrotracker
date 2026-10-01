<script lang="ts">
  import { authentication } from './auth';
  let { current }: { current: string } = $props();
  const tabs = [
    { id: 'user', label: 'User' },
    { id: 'ai', label: 'Admin · AI' },
    { id: 'accounts', label: 'Admin · Accounts' },
    { id: 'export', label: 'Export' },
    { id: 'restore', label: 'Restore' },
    { id: 'import', label: 'Import' },
    { id: 'reset', label: 'Reset' }
  ];
</script>

<nav class="report-tabs" aria-label="Settings sections">
  {#each tabs as tab}
    {#if !['ai', 'accounts', 'restore'].includes(tab.id) || $authentication.account?.is_admin}
      <a href={`/settings/${tab.id}`} aria-current={current === tab.id ? 'page' : undefined}>{tab.label}</a>
    {/if}
  {/each}
</nav>
