<script lang="ts">
  import { authentication, signOut } from './auth';
  import { clearRecipePhotos } from '../recipes/recipe-photo-draft';
  import PasswordSettings from './PasswordSettings.svelte';
  import UsernameSettings from './UsernameSettings.svelte';
  let busy = $state(false);
  let error = $state('');
  async function logout() {
    if (busy) return;
    busy = true;
    error = '';
    try {
      await signOut();
      // This origin belongs to the tracker. Reset tab drafts and in-memory
      // state; retain non-sensitive local display preferences.
      try {
        sessionStorage.clear();
      } catch {
        /* Storage can be disabled. */
      }
      try {
        await clearRecipePhotos();
      } catch {
        /* Cookie is already revoked. */
      }
      window.location.replace('/');
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not sign out.';
      busy = false;
    }
  }
</script>

<section class="card" aria-label="Signed-in account">
  <h2>Account</h2>
  <p>
    Signed in as <strong>{$authentication.account?.username}</strong
    >{#if $authentication.account?.is_admin}
      · Administrator{/if}
  </p>
  <p>
    This browser stays signed in for up to 30 days, unless you sign out or
    change your password. Signing out clears unsaved tab and recipe photo
    drafts.
  </p>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  <button disabled={busy} onclick={logout}
    >{busy ? 'Signing out…' : 'Sign out'}</button
  >
</section>
{#if $authentication.account && !$authentication.account.must_change_password}
  <UsernameSettings />
{/if}
<PasswordSettings />
