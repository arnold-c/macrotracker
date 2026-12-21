# Tauri shell over the hosted origin; offline mode is opt-in

## Purpose

Structural decision: ship the app as a Tauri 2 shell for macOS and Android
(iOS later) without changing how the server authenticates or serves the UI.

## Decision

The Tauri app opens one window on the server's own HTTPS origin (the same
origin as `TRACKER_AUTH_ORIGIN`) instead of bundling the SvelteKit build.

- The page, its API calls and the `__Host-tracker_session` cookie stay
  same-origin, so the cookie (Secure, HttpOnly, SameSite=Strict), the exact
  Origin check and relative `/api/v1` requests are unchanged.
- The server origin is fixed when the app is built (`TRACKER_APP_URL`). It
  must be HTTPS, except loopback HTTP for local development.
  *Superseded by ADR 0013: the server is now chosen in the app, and
  `TRACKER_APP_URL` is an optional default.*
- Native features are reached through Tauri IPC from that remote origin. A
  capability, added at runtime for exactly that origin, grants only the
  plugin permissions the app needs. Today that is the barcode scanner on
  mobile; macOS keeps the web `zxing-wasm` scanner.
- The shell injects a small `window.__TRACKER_NATIVE__` flag naming the
  native features it provides. The web UI uses a native feature only when
  the flag says it exists, so the same build serves browsers and the app.
- The app crate (`apps/tauri/`) is its own Cargo workspace. Tauri's large
  dependency tree stays out of the server's lockfile and plain `cargo test`.
- Generated icons, Android project files and capability schemas are created
  on the build machine, not stored as binary assets in the repository.

**Connected is the default and only mode for now.** Offline use on the
phone will be an explicit opt-in mode, chosen in the app, never the default.
It will bundle the UI and keep a local database using `tracker-core` and
`tracker-db` (ADR 0001, ADR 0004). How offline devices sync with the server,
including whether the server needs a different database engine (MariaDB was
suggested), is left to a later ADR. The phone itself would use embedded
SQLite either way.

## Consequences

- No offline use yet: the phone and Mac need Tailscale connected, as the
  web app does. An unreachable server shows the webview's error page.
- One build per server origin; changing servers means rebuilding
  (no longer true; see ADR 0013).
- `window.__TAURI__` is exposed to the hosted pages. IPC from any other
  origin (e.g. a recipe site opened in the window) has no capability.
- The service worker still registers where the webview supports it
  (Android); WKWebView on macOS skips it.
- Bundling the UI later changes the page origin to `tauri://localhost` or
  `http://tauri.localhost`. That needs non-cookie device sessions or a
  Rust-side HTTP client. This ADR defers that work to the offline mode.

## Considered options

- **Bundled UI calling the remote API**: needed for offline mode, but
  requires CORS and a new authentication scheme now, for no user benefit
  while connected.
- **PWA only**: already installable, but gives no native barcode scanner,
  widgets or path to offline logging with the shared Rust core.
