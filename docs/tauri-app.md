# Tauri app (macOS and Android)

The app in `apps/tauri/` is a Tauri 2 shell. Its window opens your
server's own HTTPS origin, so it signs in and behaves like the web app.
On Android it adds the native barcode scanner (ADR 0011, `plan-tauri.md`).
It needs the server to be reachable (Tailscale connected); there is no
offline mode yet.

Build on the Mac. The `just` recipes below run from the repository root.

## One-time setup

1. Rust via `rustup`, Xcode Command Line Tools (`xcode-select --install`)
   and Node with Corepack. Run `corepack yarn install` once from `web/`
   (icons are generated from the web build).
2. The Tauri CLI: `cargo install tauri-cli --version "^2" --locked`.
3. For Android, a JDK (17 or newer) and the SDK command-line tools are
   enough; Android Studio is optional.
   - `brew install --cask temurin@21 android-commandlinetools`. A JDK from
     the `openjdk` formula works too once linked as its caveats describe,
     so that `/usr/libexec/java_home` finds it.
   - Add to your shell profile:

     ```sh
     export JAVA_HOME="$(/usr/libexec/java_home)"
     export ANDROID_HOME="$HOME/Library/Android/sdk"
     export NDK_HOME="$ANDROID_HOME/ndk/$(ls -1 "$ANDROID_HOME/ndk" | tail -n 1)"
     export PATH="$ANDROID_HOME/platform-tools:$PATH"
     ```

   - In a new shell, accept the SDK licences (otherwise the first build
     fails with "some licences have not been accepted") and install
     `adb` and the NDK. Gradle installs the platform and build tools it
     needs on the first build. `--sdk_root` keeps Homebrew's
     `sdkmanager` on the SDK above rather than its own directory:

     ```sh
     sdkmanager --sdk_root="$ANDROID_HOME" --licenses
     sdkmanager --sdk_root="$ANDROID_HOME" platform-tools "ndk;29.0.13846066"
     ```

     (`sdkmanager --sdk_root="$ANDROID_HOME" --list` shows other NDK
     versions.) With Android Studio instead, install the same packages
     in **Settings → Languages & Frameworks → Android SDK** and use
     `/Applications/Android Studio.app/Contents/jbr/Contents/Home` as
     `JAVA_HOME`.
   - `rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`

## Choose the server

The server origin is compiled into the app as `TRACKER_APP_URL`. It must
match the server's `TRACKER_AUTH_ORIGIN` exactly, or sign-in and saving
fail the Origin check, so the `just` recipes read `TRACKER_AUTH_ORIGIN`
from `.env/server.env` and nothing else from that file. The installed
app cannot read `.env`; the origin is fixed when the app is built.

To build for a different server, export the variable; it wins:

```sh
export TRACKER_APP_URL=https://fitness.example.com
```

Only HTTPS is accepted, except `http://localhost`, `127.0.0.1` or `[::1]`
for a local development server (with `TRACKER_AUTH_ALLOW_HTTP=true` on
the server). Changing servers means rebuilding.

## macOS

```sh
just app_icons        # when the icon changes; builds create missing icons
just app_test
just app_build_mac
```

The app and a `.dmg` are written under
`apps/tauri/target/release/bundle/`. Drag **Macro Tracker** into
Applications. A locally built app is not quarantined, so Gatekeeper lets
it open; a copy downloaded from elsewhere needs **System Settings →
Privacy & Security → Open Anyway**. The app is unsigned and not notarized.

To update the installed app after a change, quit it and run
`just app_install_mac`: it builds only the `.app` and replaces
`/Applications/Macro Tracker.app`. `app_build_mac` alone never touches
the installed copy.

`just app_dev` runs a debug build directly, without bundling or
installing; right-click → **Reload** reloads the page there.

Web UI changes need no app rebuild: the app loads the UI from the
server, so deploy the server and reload the page or reopen the app.
Rebuild only for changes under `apps/tauri/` or a new
`TRACKER_APP_URL`.

## Android

1. On the phone, install Tailscale and sign in to your tailnet. Enable
   **Developer options → USB debugging** and connect it by USB
   (`adb devices` should list it).
2. Build and install:

   ```sh
   just app_android_init   # once; creates apps/tauri/gen/android
   just app_icons          # after init, so Android gets the icons
   just app_android_build
   just app_android_install
   ```

   Instead of `adb`, you can copy the `.apk` shown by the build to the
   phone and open it, allowing installs from that app when asked.

The APK is debug-signed, which is fine for sideloading onto your own
phone. Each machine has its own debug key, so an APK built on another Mac
cannot update this install without uninstalling first (which signs you
out). A release signing key is a later step in `plan-tauri.md`.

An emulator cannot reach the Mac's loopback server and Android blocks
plain HTTP, so use the HTTPS server for emulator and phone testing.

Android draws the app under the status bar and camera cutout, and its
WebView leaves the status bar out of `env(safe-area-inset-top)`. The
app's own `MainActivity` (`apps/tauri/android/MainActivity.kt`) passes
the real height to the page as the `--safe-top` CSS variable, which
`web/src/app.css` uses for the page's top padding and sticky bars.
`just app_android_init` and `just app_android_build` copy it over the
generated activity.

## Bundle identifier

The app is `io.github.arnoldc.macrotracker`. Builds before the Macro
Tracker rename used `io.github.arnoldc.fitnesstracker`, so the first new
build is a separate app to the operating system:

- **macOS**: sign in once more (cookies are stored per identifier). Old
  webview data can be removed from `~/Library/WebKit/` and
  `~/Library/Caches/` under the old identifier.
- **Android**: the new APK installs alongside the old app; uninstall the old
  one. If `apps/tauri/gen/android/` exists, delete it and run
  `just app_android_init` again, since its package path follows the
  identifier.

## What is generated, not committed

`apps/tauri/icons/`, `apps/tauri/gen/schemas/`, `apps/tauri/gen/android/`
and `apps/tauri/target/` are ignored. Commit `apps/tauri/Cargo.lock`
after the first build.

`cargo tauri android init` overwrites `gen/android/`, so changes to the
Android project live outside it and `just` copies them in: so far only
`apps/tauri/android/MainActivity.kt`. It is Tauri's template plus the
status bar inset; if a Tauri upgrade changes the template, carry those
changes into it.
