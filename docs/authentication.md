# Browser authentication and multiple accounts

The web app requires a password login. The first administrator keeps the
existing data owner's user ID; additional accounts receive generated UUIDv7
IDs. Each authenticated session selects its own diary, weights, programs,
profile, Library, imports and exports. No open registration or identity headers
are accepted. Administrators provision accounts and manage roles/recovery in
Administration. Ordinary users can send independent food/recipe copies to other
enabled accounts (`sharing.md`). Passkeys and permanent personal-data erasure
remain follow-up work in `../plan-multi-user.md`.

## First launch

Supply these variables to the **server process**, for example through your
existing private `.env/server.env` / `pass-cli run` setup:

```dotenv
TRACKER_AUTH_ORIGIN=https://your-actual-fitness-subdomain.example.com
TRACKER_BOOTSTRAP_USERNAME=username
TRACKER_BOOTSTRAP_PASSWORD=<your temporary password>
```

Replace the example origin with the exact browser origin: scheme, hostname
and port if nonstandard, with no path. The server refuses to start without
it. Do not use the Tailnet IP or localhost here if you open the app through
its HTTPS subdomain. Caddy must preserve the browser's original Origin header.
No CORS/forwarded-header inference is used for authentication.

Use the temporary password you selected for the initial bootstrap. Never
commit it or paste a real password into this document. The implementation
agent cannot edit the protected `.env/` directory, so these private launch
values still need to be supplied by the operator; no live account was seeded
by the agent.

`TRACKER_USER_ID` defaults to `single-user` and identifies the legacy data
owner **during first bootstrap only**. Use your existing owner's value for
that launch. Afterwards, SQLite accounts and verified sessions determine
ownership; this variable does not select or override signed-in users. The
JSON user backup's `user_id` identifies its original owner. Bootstrap refuses a previously populated
`users` table if the selected ID is absent; it does not reassign records or
silently create a different owner. Do not change this ID to the login username.

On first successful startup, the server:

1. Applies an additive SQLite migration for `auth_accounts`/`auth_sessions`.
2. Creates an administrator credential for the existing user ID, hashing the
   temporary password with salted Argon2id (19 MiB memory, two iterations,
   one lane, the library's current default).
3. Requires replacement of the temporary password before private APIs can
   be used. The web app presents this form immediately after sign-in.

After bootstrap, remove the two `TRACKER_BOOTSTRAP_*` values from the private
launch configuration. Subsequent starts use SQLite credentials and ignore
bootstrap values; leaving them set cannot overwrite your changed password.
Bootstrap variables are **not** a password-recovery mechanism.

The next server launch applies migrations; automated tests use temporary
fixture databases, not your `data/` or `data-bak/` directories. Keep the full
database/directory copy you already made until you have checked the deployment.

## Forgotten password / local administrator recovery

If you know your current password, change it in **Settings → User**. If you
forget it, run the host-local recovery command on the Mac mini as the OS user
that owns the database. This does not need a browser session, the old
password, `TRACKER_AUTH_ORIGIN`, AI credentials, or `pass-cli`:

```sh
/absolute/path/tracker-server recover-admin \
  --database '/absolute/path/data/spike.sqlite' \
  --user-id single-user
```

Use the built server binary and the actual database path and existing
user ID (not the username). For the original owner this was `TRACKER_USER_ID`;
additional administrators have UUIDs shown in Admin · Accounts or their JSON
backup's `user_id`. If necessary, inspect account metadata locally without
reading hashes:

```sh
sqlite3 /path/to/tracker.sqlite \
  'SELECT user_id, username FROM auth_accounts WHERE is_admin=1;'
```

`recover-admin` reads a new temporary password twice from the controlling
terminal with echo disabled. Passwords
must contain at least 12 Unicode characters, at most 1024 UTF-8 bytes, and
not be all whitespace. There is no password argument or piped-input option,
so the secret does not enter shell history or process arguments. On macOS and
other Unix hosts, terminal prompting uses `stty`; if interrupted and your
terminal's echo remains off, run `stty echo` to restore it.

Recovery resets the existing administrator's credential, re-enables it if
it was disabled, and **revokes all sessions atomically**. It prints the
unchanged login username and requires password replacement on the next
login. It never creates an account, promotes an ordinary account, changes
the data owner's ID or modifies diary/Library data. You may run it with the
server online; stopping the service first is advisable when investigating
an authentication failure or a suspected compromise.

This is an OS-authorized operation, not a web endpoint. Anyone able to run
it against the database can take over the account, just as someone with
write access to SQLite can already change credentials. Protect host access,
the binary and database permissions. Re-adding bootstrap environment values
still does **not** reset an existing account.

If the database itself is lost or broken, restore into a fresh database from
a JSON backup and bootstrap a new credential instead. See
[scheduled backups and disaster recovery](backups.md) for backup commands,
configurable cron schedules and the recovery procedure.

## Browser sessions

- Login issues a random 256-bit opaque session token in a host-only
  `__Host-tracker_session` cookie with **Secure, HttpOnly, SameSite=Strict,
  Path=/** and a **30-day** lifetime.
- JavaScript never receives the token. The frontend checks
  `GET /api/v1/auth/session` when opening the app, returning to a tab and
  after a session-change notification from another tab.
- SQLite stores a SHA-256 token hash and expiry, not the bearer token. Sessions
  survive server restarts and are checked against account state on every API
  request. Expired sessions are rejected and pruned when sessions are created.
- All data APIs, imports, exports, restore/reset and AI operations require a
  valid session. Static frontend assets remain public so they can display the
  sign-in screen; they contain no user's records.
- Unsafe API requests must include the exact configured Origin, including
  login/password/logout. API responses use `Cache-Control: no-store`.
- Login/password verification is bounded to ten attempts per minute across
  the instance, with one expensive password operation at a time. This is an
  in-memory small/private-instance limit, not a distributed rate limiter.

**No base64 signing/encryption key is needed for login cookies.** This is a
server-side session design, not a signed client-side JWT. The existing
`TRACKER_AI_VAULT_KEY` is separate and still needed if persisting encrypted AI
credentials or users' Tandoor tokens (`docs/tandoor.md`). Environment variables are injected only when executing the
server, not into the frontend build.

## Administrator account management

**Administration → Accounts** is available to enabled administrators who
have completed temporary-password setup. All mutations require the acting
administrator's current password and exact browser Origin; permissions, live
session and the verified password hash are rechecked under a SQLite write
transaction. Password verification shares the instance-wide attempt limit.

- **Create account**: choose a unique username, temporary password and optional
  Administrator role. A UUIDv7 owner ID is generated on the server; no existing
  records are reassigned. Give the password to its recipient privately. They
  must replace it before using private APIs.
- **Make administrator / Demote to user**: multiple administrators are allowed,
  not just the bootstrap account. Existing sessions use the updated role on
  their next API request. Demotion does not remove personal data or the ability
  to log in as an ordinary user.
- **Disable / Enable account**: disabling blocks sign-in, revokes every target
  session atomically and stops new background reconstruction claims. Personal
  records and credentials remain; already-running work may finish in that
  owner's context. Enabling is explicit and does not reset the password.
- **Reset password**: set a new temporary password, revoke every target session
  and require replacement on next login. This works for ordinary users and
  administrators. It does not change roles or re-enable a disabled account.
- **Export user data**: password-authorize a personal JSON export for the
  selected account. The consistent snapshot includes personal records and
  referenced catalogue foods, not credentials or sessions.
- **Delete access permanently**: remove the selected account's credentials
  and sessions. Personal records and independently shared copies remain.
  This is not data erasure; export first if records will be needed. Creating
  the same username later creates a new owner ID, not access to old records.
- The **last enabled administrator cannot be demoted, disabled or deleted**. Concurrent
  administrative operations enforce this invariant in the same transaction.
  You cannot disable or delete access to the account you are signed in to,
  even when another administrator exists. You may demote yourself only after
  another enabled administrator exists; verify their login/password replacement
  first. Other users may be disabled while signed in; their sessions are revoked.
- Use Disable for reversible revocation. Permanent access deletion cannot
  be reversed through the UI. Personal-data erasure remains separate planned
  work. The original ID need not be renamed to a UUID.

To migrate your personal records to a new account, export personal JSON, create
and sign in to the new account, and use **Settings → Import** to copy selected
records. Verify the result before disabling the original account. This does
not grant administrator rights; assign those separately. See
[personal-data.md](personal-data.md). Every user can restore an original-owner
JSON backup in **Settings → Import → Restore JSON backup**. Backup owner ID
must match their authenticated account; catalogue snapshots are matched safely,
never used to overwrite shared reference data or attach foreign private rows.
Administrators can choose another original-owner account in **Administration →
Restore**; preview and apply reauthenticate with the current administrator
password and recheck role/session inside the recovery transaction. This does
not restore account access or remap ownership; use personal import for copying.

All accounts use the same origin and shared administrator-managed AI service.
An administrator sees account metadata, not other users' diaries through the
normal APIs. The host operator still has access to SQLite, backups, AI vaults
and any enabled diagnostic logs. Keep those security-sensitive files private.

## User and administrator settings

- **Settings → User** shows the account, logout, username-change and
  password-change forms.
- Username changes require the current password and completion of temporary
  password setup. Names use 1–64 ASCII letters, numbers, dots, underscores or
  hyphens; they are not trimmed. Login and uniqueness are case-insensitive,
  while display preserves your chosen casing. Case-only renames are allowed.
- Changing the username retains the internal user ID, password, permissions
  and existing sessions. Diaries, weights, goals, Library and backup ownership
  are unchanged. Use the new name for subsequent logins; existing browser
  sessions refresh the displayed name on their next session check.
  No `.env` changes or database migration are needed to rename an account.
- Password changes require the current password and a new password of at
  least 12 Unicode characters, at most 1024 UTF-8 bytes, and not all whitespace.
  The UI also asks for confirmation. Passwords are not trimmed.
- Changing the password rotates this browser's session and revokes all other
  sessions atomically. Neither diary nor Library history is changed.
- **Administration → AI** contains the existing instance-wide AI settings.
  Non-admin sessions cannot manage keys, model routing or diagnostic controls;
  authorization is enforced by the API as well as the UI.
- Logout revokes this session, clears tab drafts and recipe photo drafts, and
  reloads the app to discard in-memory private page/queue state. Display
  preferences remain. Unsaved drafts will be lost on explicit logout.
- Session expiry may preserve tab drafts for the **same owner**. Signing in as
  a different owner clears tab drafts/photo drafts and reloads private page/queue
  state; photo reads also check their recorded owner. Other tabs recheck sessions
  after notifications and when returning to a tab. The first launch after this
  upgrade clears legacy unscoped drafts. Physical shared-device use remains
  outside the product requirements.

Ordinary JSON/CSV backups exclude credentials and sessions. Restoring/resetting
personal data does not reset your login. A whole-instance SQLite backup does
contain password hashes and session hashes; protect it as security-sensitive.

## Caddy / Cloudflare / Tailnet deployment

Confirmed topology: a **DNS-only Cloudflare A record** resolves the app
subdomain to the Mac mini's reserved Tailscale IP. Caddy and the tracker run
on the Mac mini; Caddy provides trusted HTTPS, with Tailnet-only incoming
access. This does not need Cloudflare Access or an orange-cloud proxy.

- Restrict the app's Caddy listener to the Tailnet interface and apply the
  intended Tailscale ACLs/grants. A DNS-only record alone is not access control.
- Keep the Rust service on loopback (the existing `127.0.0.1:3001` development
  alias is suitable for same-host Caddy). Do not expose it separately.
- Keep the fitness hostname off any public Caddy listener and do not enable
  a public Cloudflare Tunnel route or Tailscale Funnel for it.
- DNS-01 certificate validation permits trusted HTTPS without opening public
  validation ports. Caddy's Cloudflare DNS module needs an appropriately
  scoped token; certificate issuance is independent of app-session storage.
- Verify a non-Tailnet client cannot reach either the sign-in page or the API.
  Then verify a Tailnet browser without cookies gets a sign-in screen and
  HTTP 401 on private API endpoints.

For localhost-only development, explicitly set
`TRACKER_AUTH_ORIGIN=http://localhost:3001` and
`TRACKER_AUTH_ALLOW_HTTP=true`. This permits a non-Secure `tracker_session`
cookie **only** for a configured loopback origin. It is never an automatic
fallback and must not be used for the HTTPS deployment. A Vite development
frontend must use its own browser origin in this variable and proxy to the
actual backend port; `web/vite.config.ts` currently points at port 3000.

## Assumptions and review items

- Thirty days is a fixed absolute lifetime; no idle timeout or optional
  "remember me" toggle yet. Decide whether to shorten/add these later.
- Temporary passwords require immediate replacement; users can subsequently
  change them in their profile. No temporary-password expiry is implemented
  yet; bootstrap happens locally with the operator's supplied secret.
- Each request resolves ownership from its verified session, not a global
  owner setting. Foreign food/recipe IDs and restore dependencies are checked;
  conflicts belonging to another account do not expose its private row values.
- The exact production hostname was not provided. It must be configured before
  launch; passkeys should later use that same stable hostname.
- Other administrators can authorize web password recovery in Admin · Accounts.
  Use the host-local `recover-admin` operation above when no administrator can
  sign in. Do not delete credentials or change `TRACKER_USER_ID` as an improvised
  recovery step. Temporary-password expiry remains unimplemented for both
  bootstrap and administrator-created credentials.
- Live browser/Caddy validation and iPhone testing are still required; tests
  exercise session handling, origin checks and data preservation locally.
