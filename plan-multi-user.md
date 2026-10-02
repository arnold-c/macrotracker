# Multi-user implementation plan (draft)

Status: multiple password accounts, session-derived ownership, administrator
provisioning/promotion/demotion/disable/web recovery and host-local recovery
are implemented. Personal JSON portability and direct food/recipe sharing are
implemented separately. Passkeys, permanent deletion and temporary-password
expiry remain planned.
See `docs/authentication.md` for deployment setup and review assumptions.
Confirmed requirements are recorded below; implementation recommendations and
remaining choices are explicitly distinguished.
See `CONTEXT.md`, `plan.md` and ADRs 0004 and 0009 for existing semantics.

## Requested outcome

- A separate account per person, each with a username/password and optional
  passkey sign-in. Password and passkey access identify that same person.
- A stable HTTPS subdomain of the owner's main site. Its Cloudflare DNS-only
  A record resolves to the Mac mini's reserved Tailscale IP; Caddy and the
  tracker both run on the Mac mini with HTTPS and Tailnet-only incoming access.
- Only Tailnet-authorized devices can reach the app, including its login/API.
- Users can share custom foods and recipes, then edit independent copies
  without changing anyone else's version.
- Personal diaries, weights, profiles, programs and targets remain private
  from other ordinary users.
- Administrator creates accounts and temporary passwords. Users can change
  their own password in their profile; recovery requires admin authorization.
- Multiple accounts may be administrators; administration is not reserved for
  the bootstrap account. Administrators can assign another user's administrator
  role and remove it. Role changes require recent administrator authentication
  and server-side authorization. Prevent deletion, disabling or demotion of the
  last enabled administrator; enforce this atomically under concurrent changes.
- Account management and instance-wide AI keys/configuration belong in
  administrator-only settings, with server-side permission checks.
- Start with manual food/recipe sharing, recursively copying dependencies.
  Later add an explicitly published shared catalogue/search source; saving
  remains personal by default.
- Users have their own devices; all accounts use the same server. Shared
  physical client devices are not a product requirement.

## Current foundations and gaps

- `crates/db/src/schema.rs`: `users` retains its stable ID and creation time.
  Separate `auth_accounts` and `auth_sessions` tables now hold credentials and
  revocable browser sessions. Foods and personal records already carry
  ownership; reference foods have a NULL owner (ADR 0004).
- `crates/server/src/request_context.rs`: personal handlers require an
  authenticated owner context installed by `auth.rs`, cloned per request from
  the verified session. Production rejects missing context; only unprotected
  unit-test fixtures have a configured-owner fallback. `TRACKER_USER_ID`
  (default `single-user`) selects the original owner during first bootstrap,
  not the owner of subsequent requests. Existing accounts/records keep IDs.
- `crates/db/src/recipes.rs`: ingredients reference food IDs. Copying just
  a recipe row would leave shared mutable custom-food/nested-recipe links.
- `crates/server/src/ai_key.rs`: credentials, task routing and fallback remain
  instance-wide, administrator-managed services usable by ordinary users.
  Metadata/configuration/payload diagnostics require administrator permissions.
- `crates/server/src/library.rs`: background reconstruction claims pending jobs
  across enabled accounts transactionally and retains each job's actual owner.
  Disabled accounts receive no new claims; in-flight work can finish scoped to
  its original owner.
- Same-owner recovery remains distinct, and its web routes require admin rights.
  Portable personal import copies selected records into the verified session's
  owner, including when source/destination IDs differ. Foreign food/recipe IDs,
  omitted legacy references and child-record ownership are checked; review never
  exposes private foreign-row values. Incompatible program timelines are rejected.
- Browser account switches clear drafts/photos and reload in-memory queues/pages;
  a pending marker triggers another cleanup after reload to discard late writes.
  Photo reads verify owner metadata. Same-owner expiry can preserve drafts;
  non-sensitive presentation preferences remain browser-local. Shared physical
  client devices remain out of scope.

## Recommended design

### Account and authentication

Keep a stable internal user ID separate from the login username and display
name. Password and passkeys are credentials for the same account, not
separate accounts. Passkeys authenticate the app user, not the Tailnet device.

Confirmed: administrator-created accounts with temporary passwords, no open
registration. Users can change their password in their profile. Recommend
expiring temporary passwords and mandatory replacement on first login, before
normal app access or passkey enrollment. No email infrastructure initially.
First-admin bootstrap must not be an unprotected web endpoint; use a local
setup operation on the Mac mini.

Recovery is an administrator-only action requiring recent verification of the
administrator's own password. The admin sets a new temporary password, not
reads the old one. Recommend revoking the recovered user's sessions and
requiring password replacement; handle lost passkeys explicitly rather than
silently deleting all credentials. Never ask an ordinary user to enter or know
the administrator's password. Admin password re-entry authorizes a recovery
action; a passkey may still be used for the administrator's normal sign-in.

Hash passwords with Argon2id, individual salts and benchmarked parameters.
Use a maintained Rust WebAuthn implementation rather than writing the protocol.
Support multiple named passkeys per account and removal of lost credentials.
Only authenticated, recently verified users can enroll credentials. Validate
short-lived, single-use ceremonies, configured origin/RP ID and user verification.
A passkey sign-in should not also require the password. Username-first sign-in
is a simple starting flow; evaluate discoverable credentials for username-free
sign-in without confusing app accounts with Tailnet identities.

Use revocable server-side sessions with opaque random tokens; store token
hashes, not raw tokens. Use host-only Secure, HttpOnly, SameSite cookies, session
rotation after authentication, CSRF protection/origin checks for mutations,
login rate limits and generic authentication errors. Define idle/absolute expiry
and a separate bounded "remember this device" policy. Revoke sessions on account
disabling/recovery and provide logout of this/all devices. Credential changes
require recent authentication; prohibit removal of the last usable sign-in method
unless a deliberate recovery path is available.

### Storage and ownership

Recommendation: keep one SQLite database with strict per-user ownership,
plus the existing shared reference catalogue. This is one database, NOT one
shared account: Alice and Bob have different user IDs and private records.
A private library does not require a private physical database.
Separate database files would complicate migrations,
reference-data storage, transactions, imports and sharing without being needed
for the requested independent edits.

Every request gets its user from a verified session, never a client-supplied
`user_id`. Every lookup/mutation and referenced food/portion/ingredient must
be authorized. Public reference foods can be read, not edited by users.
Do not use NULL ownership to publish mutable personal recipes.

This isolates ordinary app users, not the operator of the Mac mini: the server
administrator can still access the database and backups. End-to-end privacy
from the host operator would be a different, much larger requirement.

### Sharing by snapshot and copy (implemented)

Confirmed v1: direct delivery from selected Diary or Library custom foods and
recipes into other enabled users' Library. This supersedes the earlier
preview/accept recommendation. The picker exposes enabled usernames, excluding
the sender. There are no public links, inboxes, live updates or catalogue
publication. Usage: `docs/sharing.md`; decision: ADR 0010.

- Generate new recipient-owned IDs and copy nutrients, portions, barcodes,
  yields, ingredients, nutrition basis and source references atomically.
- Recursively copy personal dependencies, including imported ingredients and
  hidden snapshots/variants; retain shared reference-catalogue IDs. Diary
  variants become ordinary editable recipient recipes without an original link.
- Deduplicate definitions within each graph. Skip previously shared live copies
  with warnings, and reuse existing recipient dependency copies without
  overwriting their edits. Never merge by names/barcodes. A deleted copy can
  be explicitly shared again as a new row.
- Bound graph size/depth, reject cycles, unavailable roots and foreign personal
  dependencies; validate all recipients before writing. No partial deliveries.
- No diary history, usage counts/last quantities, favourites, barcode overrides,
  credentials or staging/job/error metadata. Photos are omitted unless the
  sender explicitly includes them, including nested photos.
- Later sender edits/deletion do not affect delivered copies. Re-sharing is
  not an update mechanism; merging/replacing copies remains deferred.
- Copies are self-contained in personal JSON backups. Instance-local duplicate
  bookkeeping is retained by SQLite backups, not personal JSON exports.

Example acceptance case: Alice shares a stew containing her custom stock and
another recipe. Bob copies it and changes the stock/ingredients. Alice's
recipe, Bob's saved history and every other recipient's copy stay unchanged.

### Later: explicitly published shared catalogue

Confirmed direction: add a shared food-search source alongside USDA, OFF,
Custom and other existing sources, with working label **Custom shared**.
This is a logical catalogue; a separate physical database is not required.

- Saving a recipe/custom food still defaults to the personal Library.
- An explicit **Publish a shared copy** action copies a snapshot and its
  recursive mutable dependencies into the catalogue. It then becomes
  discoverable to other app users without individually sending it to each.
- Publication does NOT make every personal save automatically shared.
- **Copy to my Library** produces an independent editable version. Shared
  catalogue definitions must not retain references to private mutable foods.
- Recommend immutable published versions with a future serialized snapshot
  format, so publication and customization cannot rewrite other users' logs.
  Direct v1 sharing uses transactional database copies, not a pending-share
  serialization format.
- Catalogue editing/moderation, update notifications, direct logging versus
  mandatory personal import, and withdrawal rules remain future decisions.
  Reserve a publication boundary now; do not implement the whole catalogue
  in the initial login/share release.

### Administrator-only settings

Confirmed: account creation/recovery, administrator-role assignment/removal
and AI key management are admin-only. Multiple administrators are supported
now, not only the original bootstrap account.
Protect the last enabled administrator against deletion, disabling and demotion;
role changes take effect on subsequent API requests, not just after a new login.
Move key metadata, add/remove/select controls, provider endpoints and task/model
routing into administrative settings; ordinary users can use configured AI
features but cannot inspect or alter service configuration. Enforce permission
checks on APIs, not just hidden navigation. Recommend keeping payload-logging
controls here too, because diagnostics can contain any user's food text.

### Application-wide per-user diagnostics (confirmed requirement; planned)

Administrator settings must offer opt-in logging across the application, with
separate files for each authenticated user so the operator can retrospectively
troubleshoot bugs. This is separate from the existing temporary AI payload log.
Bind events to verified account IDs; put anonymous/startup events in an instance
log rather than creating files from submitted login names. Recommend request
IDs, route templates, status/timing, safe validation reasons and background-job
outcomes; never collect credentials, cookies, headers, query strings or complete
uploaded JSON/health records by default. Restrict controls/access to admins and
keep files private and outside personal JSON exports/backups. Retention, file
rotation, automatic shutoff and client-side error coverage remain unresolved.

## Remaining decisions and recommendations

Resolve these one at a time; agreed requirements above are not reopened.

| Decision | Recommended starting point |
| --- | --- |
| Temporary password lifecycle | Expire temporary passwords; require first-login replacement. |
| Sharing delivery (resolved) | Direct Library copies to selected enabled usernames. |
| Sharing lifetime (resolved) | Independent copy; repeat shares skip with warnings, no automatic updates or remote revocation. |
| Diagnostic controls | Admin-only payload logging; short retention and disclosure that it can contain users' food text. |
| Sessions | Bounded persistent sign-in on personal devices; visible active account and explicit logout. Choose expiry durations before implementation. |
| Exact hostname | Private network topology is confirmed. Configure the actual browser origin for this login release; pin the same stable domain for later WebAuthn. |
| Administration/privacy | Admin manages accounts, without normal UI access to others' diaries; disclose operator access to server files/backups. |

Shared client devices are out of scope, but browser drafts still need account
namespacing/cleanup for logout, recovery or later sign-in as a different user.

### Personal JSON data portability (implemented)

Users must be able to import selected personal JSON data into the account
currently signed in, regardless of the source account's internal ID. Offer
selection of diary records, custom foods/recipes, weigh-ins and goals/programs,
with explicit handling of required dependencies. This is a personal-data copy,
not a credential restore, account-role change or access to the source account.
Keep same-owner JSON recovery and whole-instance SQLite backup distinct.
The recovery web restore still requires the original owner ID. A separate
personal export/import supports category selection, destination-scoped UUIDs,
repeat imports and automatic dependencies without publishing personal copies.
Merge is the default; differing duplicates and obsolete child values require
keep/replace review before the atomic import. “Progress” means Goals & Programs;
calculated charts are not imported. Profile/preferences are separate, optional
categories. Exact matches are skipped. See `docs/personal-data.md` for category
boundaries, duplicate identity and legacy-export limitations.

Account deletion/data retention remains to be specified before shipping
destructive account controls. Email login, SSO, offline sync and the future
native iOS passkey association are not prerequisites for this first web release.

## Staged implementation

1. **Finish deployment and lifecycle choices.** Account provisioning,
   admin-authorized recovery, manual sharing and admin-managed AI are agreed.
   Proxy placement and DNS-only Tailnet ingress are confirmed. Initial login
   uses mandatory password replacement and a fixed 30-day session lifetime;
   configure the actual hostname and review these lifecycle defaults.
   Record accepted vocabulary in `CONTEXT.md`; add an ADR only for a
   consequential trade-off once accepted.
2. **Structural preparation (implemented).** Separate shared server resources from a
   request's user context; pass owner context through background jobs and AI
   calls. Keep current single-user behavior during this refactor and run
   focused regression tests before introducing authentication.
3. **Ownership audit and migration (password-account slice implemented).** Test all reads/writes and foreign-ID
   inputs, including search, barcode, recipe dependencies, import/export,
   restore/reset and historical recalculation. Bind the existing user ID to
   the first account without rewriting its records; take a full backup first.
4. **Accounts/passwords/sessions (implemented except credential expiry/tokens).** Add append-only schema migrations for
   account metadata, credentials, sessions and provisioning/recovery tokens.
   Protect every data API; allow only deliberate authentication/bootstrap
   routes unauthenticated. Disable the global-user bypass in deployed mode.
   Add login/logout, profile password changes, forced temporary-password
   replacement and administrative account management with password re-entry
   for recovery. Add administrator-role assignment/removal with recent
   authentication, support multiple administrators and atomically protect the
   last enabled administrator. Move AI settings behind admin API authorization.
   The additional-account release reuses existing auth tables; existing owner IDs
   and records are not rewritten. Deletion/retention and temporary-password expiry
   still need defined policies; no provisioning/recovery token delivery is shipped.
5. **Passkeys.** Add enrollment, sign-in and credential management using the
   final domain. Test password/passkey access, multiple credentials, expired
   challenges, replay, wrong origin/RP ID and recovery. Validate on actual
   iPhone Safari/installable web app and desktop hardware/browser combinations.
6. **Share/copy (implemented).** Direct recipient-owned Library delivery with
   atomic dependency copying, ownership checks, graph bounds and duplicate
   warnings. Photos require explicit inclusion. Diary snapshots and existing
   edit defaults are preserved; copies remain self-contained in backups.
   `docs/sharing.md`, ADR 0010.
7. **Client and deployment hardening (client safeguards implemented; operator checks pending).** Namespace or clear browser queues,
   recipe/photo drafts and caches on logout/account change. Ignore stale
   responses from the previous session. Do not cache private API responses
   across accounts. Verify backups, rollback and session revocation before
   enabling the second real account.

## Deployment checks

- A public-looking hostname is compatible with Tailnet-only access, but a
  private upstream connection alone is not sufficient. A public Caddy ingress
  could still expose the login/API to the internet. Restrict ingress via
  Tailnet binding/ACLs or an equivalent enforced access boundary.
- Cloudflare DNS hosting alone does not expose the app. Recommended private
  topology: DNS-only app record (grey cloud) resolving to the Caddy host's
  Tailnet IP, or equivalent split DNS; Caddy accepts this app only via its
  Tailnet interface and ACLs. Keep the public main site's ingress separate.
- A Cloudflare-proxied record (orange cloud) or public Cloudflare Tunnel
  hostname creates a different public ingress path. A private upstream does
  not restrict original visitors to the Tailnet. Cloudflare Access can add
  identity/device policy, but ordinary Access login alone is not proof of
  Tailnet membership. Do not assume it satisfies the requested network rule.
- Use a browser-trusted TLS certificate on the canonical hostname. Caddy can
  obtain one using Cloudflare DNS-01 with the appropriate DNS provider module
  and a narrowly scoped API token, without exposing an HTTP validation port.
  Certificate issuance and DNS hosting do not require Cloudflare HTTP proxying.
  On a Caddy host also serving public sites, verify the app hostname is NOT
  routed by the public listener as well as by the private one.
- Pin WebAuthn origin and RP ID in configuration rather than trusting request
  Host or arbitrary forwarded headers. Avoid using the main site's parent
  domain as the RP ID unless cross-subdomain credential scope is intended.
- The Rust service should be reachable only from its trusted proxy. Trust
  forwarded host/protocol/client-IP headers only from that proxy; sanitize
  incoming headers. Configure proxy-aware cookies, limits and HTTPS handling.
- Test that non-Tailnet clients cannot reach the login page or API; Tailnet
  clients without an app session must still be denied personal data.
- Tailscale identity headers are not an app login in this design; do not accept
  them as a user ID. Network membership and application identity are separate.
- Inventory same-origin URL fetches/AI adapters so recipe imports and lookup
  cannot become an SSRF path into the Tailnet; constrain schemes, redirects
  and private-network destinations, and keep configured provider URLs admin-only.
- Changing the hostname/RP ID can require passkey re-enrollment. Choose it
  before registering production passkeys.

## Release acceptance tests

- Two concurrent sessions resolve different users without global state races.
- Multiple administrators can provision/recover accounts and manage AI settings.
  Ordinary users cannot change administrator roles. Promotion/demotion updates
  existing sessions' effective permissions on their next request. Concurrent
  demotion, disabling and deletion cannot remove the last enabled administrator.
- Users cannot read/edit/delete another user's records via guessed IDs,
  bulk actions, restore payloads, food references or background jobs.
- Shared-copy dependencies survive sender edits and deletion; repeated shares
  skip with warnings and never overwrite recipient edits. Photos are opt-in.
- Historical nutrient snapshots change only under the existing owner's explicit
  recalculation behavior, never because another user edited a source recipe.
- Logging out and signing in as another user exposes no old queues/photos,
  cached private data or delayed results; ordinary users cannot manage AI keys.
- Existing data and imports work after migration; user and whole-instance
  backups have distinct scopes and exclude secrets from ordinary user exports.
- Wrong-origin/replayed passkey ceremonies, CSRF, expired/revoked sessions,
  disabled accounts and non-Tailnet connections are rejected.
