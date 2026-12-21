<script lang="ts">
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import SettingsTabs from '$lib/ui/SettingsTabs.svelte';
  import AdminTabs from '$lib/accounts/AdminTabs.svelte';
  import { page as route } from '$app/state';
  import MacroFactorImport from '$lib/data-transfer/MacroFactorImport.svelte';
  import { authentication } from '$lib/accounts/auth';
  import UserSettings from '$lib/accounts/UserSettings.svelte';
  import ThemeSettings from '$lib/ui/ThemeSettings.svelte';
  import AppConnection from '$lib/ui/AppConnection.svelte';
  import ColourSchemes from '$lib/ui/ColourSchemes.svelte';
  import RecoveryImport from '$lib/data-transfer/RecoveryImport.svelte';
  import ResetData from '$lib/data-transfer/ResetData.svelte';
  import ExportData from '$lib/data-transfer/ExportData.svelte';
  import PersonalDataImport from '$lib/data-transfer/PersonalDataImport.svelte';
  import AdminAccounts from '$lib/accounts/AdminAccounts.svelte';
  import AiCredentials from '$lib/ai/AiCredentials.svelte';
  import TandoorSettings from '$lib/tandoor/TandoorSettings.svelte';
  import TandoorPrivateHosts from '$lib/tandoor/TandoorPrivateHosts.svelte';

  let administrative = $derived(
    route.url.pathname.startsWith('/admin') ||
      ['ai', 'accounts'].includes(route.url.pathname.split('/')[2]),
  );
  let section = $derived(
    route.url.pathname.split('/')[2] || (administrative ? 'overview' : 'user'),
  );

</script>

<svelte:head><title>Settings · Macro Tracker</title></svelte:head>
<main>
  <AppHeader
    title={administrative ? 'Administration' : 'Settings'}
    themeToggle
  />
  {#if administrative}
    <AdminTabs current={section} />
    {#if !$authentication.account?.is_admin}<p class="error" role="alert">
        Administrator access is required.
      </p>
    {:else if section === 'overview'}
      <section class="card">
        <h2>Instance administration</h2>
        <ul>
          <li>
            <a href="/admin/ai">AI credentials, routing and diagnostics</a>
          </li>
          <li><a href="/admin/accounts">User accounts and access</a></li>
          <li>
            <a href="/admin/tandoor">Tandoor hosts on private networks</a>
          </li>
          <li><a href="/admin/restore">Restore account backup</a></li>
        </ul>
      </section>
    {/if}
  {:else}<SettingsTabs current={section} />{/if}
  {#if section === 'user'}<UserSettings />{/if}
  {#if section === 'appearance'}
    <ThemeSettings />
    <ColourSchemes />
  {/if}
  {#if section === 'app'}<AppConnection />{/if}
  {#if section === 'tandoor' && !administrative}<TandoorSettings />{/if}
  {#if section === 'tandoor' && administrative && $authentication.account?.is_admin}
    <TandoorPrivateHosts />
  {/if}
  {#if section === 'accounts' && $authentication.account?.is_admin}<AdminAccounts
    />{/if}
  {#if section === 'ai' && $authentication.account?.is_admin}
    <AiCredentials />
  {/if}
  {#if section === 'export'}
    <ExportData />
  {/if}
  {#if section === 'restore' && (!administrative || $authentication.account?.is_admin)}
    <RecoveryImport {administrative} />
  {/if}
  {#if section === 'import'}
    <PersonalDataImport />
    <RecoveryImport />
    <MacroFactorImport />
  {/if}
  {#if section === 'reset'}
    <ResetData />
  {/if}
</main>

