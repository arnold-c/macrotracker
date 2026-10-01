# Browser authentication (single-account release)

The web app now requires a password login. This first slice supports **one
administrator account**, attached to the existing data owner's user ID. It
adds no registration or account-switching API. Multiple accounts, passkeys,
administrator-assisted recovery and recipe sharing remain follow-up work in
`../plan-multi-user.md`.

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

`TRACKER_USER_ID` keeps its existing meaning and defaults to `single-user`.
Use the same value as your current server/data owner. The JSON user backup's
`user_id` identifies that owner. Bootstrap refuses a previously populated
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
credentials. Environment variables are injected only when executing the
server, not into the frontend build.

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
- **Settings → Admin · AI** contains the existing instance-wide AI settings.
  Non-admin sessions cannot manage keys, model routing or diagnostic controls;
  authorization is enforced by the API as well as the UI.
- Logout revokes this session, clears tab drafts and recipe photo drafts, and
  reloads the app to discard in-memory private page/queue state. Display
  preferences remain. Unsaved drafts will be lost on explicit logout.
- A session expiring does not erase tab drafts: this single-account release
  lets the same person sign back in. This is not a shared-device design.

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
- Only one configured administrator may log in. The existing fixed data-owner
  context is deliberately retained for this slice, with sessions checked
  against that owner. Per-request multi-user ownership is the next phase.
- The exact production hostname was not provided. It must be configured before
  launch; passkeys should later use that same stable hostname.
- Admin account creation/recovery screens and a local last-admin recovery
  operation are deferred. If the sole administrator forgets their password,
  there is no web recovery path in this release. Do not delete credentials or
  change `TRACKER_USER_ID` as an improvised recovery step.
- Live browser/Caddy validation and iPhone testing are still required; tests
  exercise session handling, origin checks and data preservation locally.
