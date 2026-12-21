# The app's server is chosen in the app, not at build time

## Purpose

Behavioral decision: let one Android or macOS build connect to any Macro
Tracker server, so releases can be shared (Obtainium, a `.dmg`) and
people can use the app with their own self-hosted server. Replaces the
"fixed when the app is built" part of ADR 0011; the rest of ADR 0011
stands.

## Decision

- The window starts on the bundled setup page (`apps/tauri/dist/`). It
  asks for the server's origin (typed, or scanned as a QR code on
  mobile), checks it can be reached and then replaces itself with the
  server's own origin. Pages, cookies and the Origin check stay exactly
  as in ADR 0011.
- The chosen origin is saved as plain text in the app's config
  directory and opened on later launches. The address rule is
  unchanged: HTTPS without a path, or loopback HTTP for development.
- `TRACKER_APP_URL` is optional. When set at build time it is the
  server used until another is chosen, so development builds skip the
  setup page. Release builds leave it empty.
- The setup page reaches the shell through app commands, which Tauri
  allows only from local pages. Server pages get no app commands: to
  change servers, they navigate to `https://change-server.invalid/`,
  which the shell intercepts and turns into the setup page. The
  `changeServer` flag in `window.__TRACKER_NATIVE__` tells the web UI
  that this works.
- Plugin permissions are granted at runtime: the barcode scanner to the
  local setup page (QR scan), and to each chosen server's origin.
- The server's **Settings → App** shows its origin and a QR code for
  the setup page to scan.

## Consequences

- One build serves everyone; switching servers needs no rebuild.
- A server's grant lasts until the app quits, so after switching servers
  the previous origin keeps barcode-scanner access for the rest of that
  run. It is no longer loaded in the window, so the exposure is small.
- An unreachable server at launch shows the setup page's Retry and
  Change server instead of the webview's error page. Losing the server
  while it is open still shows the webview's page.
- Typing the wrong host gives a server that fails the Origin check;
  Settings → App shows the exact address to enter.

## Considered options

- **One build per server (ADR 0011)**: simplest, but every person
  needs their own build, and releases embed the publisher's hostname.
- **App manifest granting app commands to server origins**: lets the
  web UI call `change_server` directly, but once an app manifest exists
  every command needs explicit permissions, even from local pages. That
  is more configuration than a reserved URL for one action.
- **Deep links (`macrotracker://connect?…`)**: convenient from a phone
  browser, but needs per-platform registration; scanning the QR code
  covers the same need.
