<script lang="ts">
  import { authentication } from './auth';
  let { current }: { current: string } = $props();
  const tabs = [
    { id: 'ai', label: 'AI' },
    { id: 'accounts', label: 'Accounts' },
    { id: 'tandoor', label: 'Tandoor' },
    { id: 'restore', label: 'Restore' },
  ];
</script>

{#if $authentication.account?.is_admin}
  <nav class="report-tabs" aria-label="Administration sections">
    {#each tabs as tab}
      <a
        href={`/admin/${tab.id}`}
        aria-current={current === tab.id ? 'page' : undefined}>{tab.label}</a
      >
    {/each}
    <a href="/settings/user">Personal settings</a>
  </nav>
{/if}
