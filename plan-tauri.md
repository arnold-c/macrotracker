# Plan: Tauri apps (macOS, Android; iOS later)

Decision: ADR 0011. Setup and build steps: `docs/tauri-app.md`.

## Stage 1 – connected shell (in progress)

- [x] `apps/tauri/` crate in its own Cargo workspace; window opens the
      server origin given by `TRACKER_APP_URL` (HTTPS, loopback HTTP only).
- [x] `just` recipes for icons, desktop and Android builds; setup docs.
- [x] Native barcode scanner on Android/iOS via
      `tauri-plugin-barcode-scanner`, granted only to the server origin.
- [x] Web scanner uses the native scanner when the shell advertises it,
      otherwise `zxing-wasm`.
- [ ] First build on the Mac: commit `apps/tauri/Cargo.lock`; run
      `cargo test` in `apps/tauri/`.
- [ ] Verify on macOS: login persists across restarts, web barcode and
      label-scan cameras, recipe photo upload, CSV import/export downloads.
- [ ] Verify on Android: same checks, plus the native scanner, the back
      button and the camera permission prompt.
- [x] `android init` output stays uncommitted; changes live in
      `apps/tauri/android/` and `just` copies them in (so far the
      `MainActivity` that passes the status bar height as `--safe-top`,
      and release signing).
- [x] Release signing and GitHub releases for Obtainium:
      `just app_android_keystore`; the release workflow signs the APK
      (`docs/releases.md`).
- [x] First signed release: v0.1.0 published with the APK and `.dmg`.
- [ ] Install v0.1.0 with Obtainium, then update it to a second release
      on the phone.
- [x] macOS releases: `.github/workflows/release.yml` builds the
      universal ad-hoc-signed `.dmg` and updates the Homebrew cask in
      `arnold-c/homebrew-tap`.
- [ ] `brew install --cask arnold-c/tap/macro-tracker`, Open Anyway,
      and `brew upgrade` to a second release.
- [x] Server binaries for macOS and Linux and the
      `macro-tracker-server` Homebrew formula in each release
      (`docs/releases.md`).
- [ ] First server release: `brew install
      arnold-c/tap/macro-tracker-server`, `brew services start`, and a
      download install on Linux.
- [x] One-command releases: `just release X.Y.Z`; the tag is the
      version, and CI builds and signs the APK too.
- [ ] First CI-signed APK (v0.1.2): check it updates the Obtainium
      install and that the native scanner works (ML Kit keep rule).

## Stage 1b – server chosen in the app (ADR 0013)

- [x] Setup page asks for the server (typed, or QR scan on mobile),
      checks it is reachable and saves it; `TRACKER_APP_URL` is an
      optional built-in default, left empty in releases.
- [x] Settings → App shows the server's origin and QR code, and offers
      Change server inside the app.
- [ ] Verify on Android and macOS: first-launch setup, QR scan, Retry
      when Tailscale is off, Change server, and a built-in-server build.

## Stage 2 – shell polish

- [ ] Open other origins (recipe sources, Open Food Facts) in the system
      browser instead of the app window.
- [ ] A local "cannot reach server" page with retry, instead of the
      webview's error page (done at launch by the setup page; still
      missing when the server is lost while open).
- [ ] Downloads (exports, backups) save to a user-visible folder.

## Stage 3 – iOS and widgets (plan milestone 7)

- [ ] iOS target with the same shell; WidgetKit extension reading
      `GET /api/v1/summary/today`.

## Stage 4 – opt-in offline mode (needs its own ADR)

- [ ] Choose a mode in the app: Connected (default) or Offline.
- [ ] Bundle the UI; device-scoped authentication for sync.
- [ ] Local SQLite through `tracker-db`; sync protocol and conflict policy
      on the ADR 0004 schema; decide whether the server database changes.
