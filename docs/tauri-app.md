# Tauri app (macOS and Android)

The app in `apps/tauri/` is a Tauri 2 shell. Its window opens a Macro
Tracker server's own HTTPS origin, so it signs in and behaves like the
web app. The server is chosen in the app, so one build works with any
server (ADR 0013). On Android the app adds the native barcode scanner
(ADR 0011, `plan-tauri.md`). The server must be reachable, for example
with Tailscale connected; there is no offline mode yet.

The bundled setup page (`apps/tauri/dist/index.html`) asks for the
server, checks it can be reached, then hands the window over to it. A
server page reopens the setup page by navigating to
`https://change-server.invalid/`, which the shell intercepts
(`web/src/lib/ui/native-shell.ts`).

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

The app opens one Macro Tracker server, chosen on the phone or Mac
(ADR 0013). On first launch its setup page asks for the server's
address:

- **Scan the QR code** (Android): on the server, open
  **Settings → App** in a browser, then tap **Scan QR code** in the app.
- **Type the address**, such as `https://fitness.example.com`.
  `https://` is assumed when left out.

The address must match the server's `TRACKER_AUTH_ORIGIN` exactly, or
sign-in and saving fail the Origin check. **Settings → App** shows it.
Only HTTPS is accepted, except `http://localhost`, `127.0.0.1` or `[::1]`
for a local development server (with `TRACKER_AUTH_ALLOW_HTTP=true` on
the server).

The app remembers the server. Each time it starts, it checks the
server can be reached before opening it. If not, it shows
**Retry** and **Change server** (for example, when Tailscale is
disconnected). To switch servers later, use **Settings → App → Change
server** in the app. Each server has its own sign-in.

### Built-in server for development builds

The `just` build recipes skip the setup page by building in the
server's `TRACKER_AUTH_ORIGIN` from `.env/server.env` as
`TRACKER_APP_URL`. They read nothing else from that file. The app uses
this built-in server until another one is chosen with **Change
server**. To build in a different server, export the variable; it wins:

```sh
export TRACKER_APP_URL=https://fitness.example.com
```

An empty `TRACKER_APP_URL=` builds the app that asks for a server, as
releases do. Release builds (`just app_android_release`) always leave
it empty, so anyone can connect them to their own server.

## macOS

There are two ways to get the app onto a Mac:

- **Homebrew** (below): install published releases and update them with
  `brew upgrade`, with no build tools. Use this for everyday installs and
  for other people's Macs.
- **`just` recipes**: build the app on the Mac. Use this while changing
  the app.

### Install with Homebrew

Each release's universal `.dmg` (Apple silicon and Intel) is published
as a cask in the `arnold-c/homebrew-tap` tap:

```sh
brew install --cask arnold-c/tap/macro-tracker
brew upgrade --cask macro-tracker   # later, for new releases
```

The app is ad-hoc signed but not notarized, so macOS blocks its first
launch. Open **System Settings → Privacy & Security** and click **Open
Anyway**. Homebrew no longer offers a way around this (its
`--no-quarantine` flag was removed in Homebrew 5). Opening without the
prompt needs a paid Apple Developer ID and notarization. On first launch,
choose the server (see [Choose the server](#choose-the-server)).

Homebrew downloads the `.dmg` from this repository's GitHub releases,
which must be public for that to work.

### Build with `just`

```sh
just app_icons        # when the icon changes; builds create missing icons
just app_test
just app_build_mac
```

The app and a `.dmg` are written under
`apps/tauri/target/release/bundle/`. Drag **Macro Tracker** into
Applications. A locally built app is not quarantined, so Gatekeeper lets
it open; a copy downloaded from elsewhere needs **System Settings →
Privacy & Security → Open Anyway**. The app is ad-hoc signed
(`bundle.macOS.signingIdentity` is `-`), not notarized: Apple silicon
reports a downloaded app without any signature as damaged.

To update the installed app after a change, quit it and run
`just app_install_mac`: it builds only the `.app` and replaces
`/Applications/Macro Tracker.app`. `app_build_mac` alone never touches
the installed copy.

`just app_dev` runs a debug build directly, without bundling or
installing; right-click → **Reload** reloads the page there.

Web UI changes need no app rebuild: the app loads the UI from the
server, so deploy the server and reload the page or reopen the app.
Rebuild only for changes under `apps/tauri/`.

### Publish a macOS release

`.github/workflows/release-macos.yml` runs when a GitHub release is
published, which `just app_android_release` does (see
[Publish a release](#publish-a-release)). It:

1. checks that the tag matches `version` in `apps/tauri/tauri.conf.json`;
2. on a macOS runner, generates icons, runs `just app_test` and builds
   the universal `.dmg` with `just app_mac_release_build`, which has no
   built-in server;
3. attaches `macro-tracker-<version>-universal.dmg` to the release;
4. fills in `apps/tauri/homebrew/macro-tracker.rb.in` with the version,
   checksum and repository, and commits it to the tap as
   `Casks/macro-tracker.rb`. Prerelease tags (`v1.2.0-beta.1`) skip this
   step.

For a release made another way, run the workflow by hand:
`gh workflow run release-macos.yml -f tag=v<version>`. If no release
exists for that tag yet, the workflow creates one.

The tap update needs a `HOMEBREW_TAP_TOKEN` secret in this repository:
a fine-grained token with **Contents: Read and write** on
`arnold-c/homebrew-tap`. Without it, the workflow skips the tap with a
warning; the rendered cask is still uploaded as the run's
`homebrew-cask` artifact. Set the `HOMEBREW_TAP_REPO` repository
variable to use another tap.

## Android

There are two ways to get the app onto a phone:

- **Obtainium** (below): install published releases and get updates on
  the phone, with no build tools, USB cable or `just` recipes. Use this
  for everyday installs and for other people's phones.
- **`just` recipes**: build a debug APK on the Mac and install it over
  USB. Use this while changing the app.

Either way, the phone must be able to reach the server. For a server
on a tailnet, install Tailscale on the phone and sign in to that
tailnet first.

### Install with Obtainium

[Obtainium](https://github.com/ImranR98/Obtainium) installs Android apps
from their GitHub releases and checks those releases for updates. It
replaces `just app_android_build` and `just app_android_install` on a
phone that only needs to run the app.

1. Install Obtainium from its GitHub releases or F-Droid.
2. The repository is private, so Obtainium needs a GitHub token that can
   read it. Create a fine-grained personal access token on GitHub with
   access to `arnold-c/macrotracker` only and **Contents: Read-only**
   permission. In Obtainium, open **Settings → Source-specific →
   GitHub** and paste it into **GitHub Personal Access Token**. (Older
   Obtainium versions expect `username:token` there.) People without
   read access to the repository cannot install the app this way.
3. Tap **Add App**, enter `https://github.com/arnold-c/macrotracker`
   and tap **Add**. Obtainium shows the latest release; tap **Install**
   and allow installs from Obtainium when Android asks.
4. Open Macro Tracker and connect it to your server: scan the QR code
   from **Settings → App** on the server, or type its address (see
   [Choose the server](#choose-the-server)).
5. Obtainium checks for new releases in the background and notifies
   you when one is available. To check by hand, pull down on its app list.
   Updates keep the chosen server and sign-in.

The release APK is signed with the release key, and a debug build from
the `just` recipes is signed with a debug key. Android will not replace
an app with one signed by a different key, so uninstall a debug build
before installing a release, and the other way round. Uninstalling
signs you out.

Releases have no built-in server. Each person connects the app to a
Macro Tracker server they can reach and have an account on: their own,
or yours if you give them an account and access to your tailnet.

### Build and install with `just`

1. Enable **Developer options → USB debugging** on the phone and connect
   it by USB (`adb devices` should list it).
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
out). For installs that keep updating, publish a release and use
Obtainium.

### Publish a release

One GitHub release, tagged `v<version>`, carries both apps. On the Mac,
with the Android setup above in place, you build the signed APK and
publish the release. Obtainium then offers it as an update. Publishing
also starts the workflow that adds the macOS `.dmg` and updates the
Homebrew cask (see [Publish a macOS release](#publish-a-macos-release)).

Once, create the release signing key:

```sh
just app_android_keystore
```

This writes a PKCS12 keystore to `~/.android/macrotracker-release.jks`
and asks for its password. Set `TRACKER_ANDROID_KEYSTORE` to an absolute
path to keep it elsewhere, and `TRACKER_ANDROID_KEY_ALIAS` to use an alias
other than `macrotracker`. **Back up the keystore and its password.**
Android only installs an update signed with the same key, so if the key
is lost, every phone has to uninstall the app and install it again.

For each release:

1. Bump `version` in `apps/tauri/tauri.conf.json`. Tauri derives
   Android's `versionCode` from it, Android rejects an update whose code
   is not higher, and the release tag is `v<version>`.
2. Push the change. GitHub creates the tag on the default branch's
   head.
3. Build and publish with the keystore password in
   `TRACKER_ANDROID_KEYSTORE_PASSWORD`:

   ```sh
   TRACKER_ANDROID_KEYSTORE_PASSWORD=... just app_android_release
   ```

   To keep the password out of your shell history, store it in Proton
   Pass and put a `pass://` reference to it in `.env/android.env`, as
   for the server, then run
   `pass-cli run --env-file .env/android.env -- just app_android_release`.

`app_android_release` stops before building if the `v<version>` release
already has an APK or the keystore or password is missing. It builds an
arm64 release APK and copies it to
`gen/android/app/build/outputs/apk/universal/release/macro-tracker-<version>.apk`.
Then it runs `gh release create`, with notes generated from the
commits. If the workflow already created the release, it runs
`gh release upload` instead.
`just app_android_release_build` builds the signed APK without
publishing it.

Signing is configured by `apps/tauri/android/signing.gradle`, which
`just` copies into `gen/android/app/` and applies from its
`build.gradle.kts`. It signs release builds only when both
`TRACKER_ANDROID_KEYSTORE` and `TRACKER_ANDROID_KEYSTORE_PASSWORD` are
set, and does not change debug builds.

An emulator cannot reach the Mac's loopback server and Android blocks
plain HTTP, so use the HTTPS server for emulator and phone testing.

Android draws the app under the status bar and camera cutout, and its
WebView leaves the status bar out of `env(safe-area-inset-top)`. The
app's own `MainActivity` (`apps/tauri/android/MainActivity.kt`) passes
the real height to the page as the `--safe-top` CSS variable, which
`web/src/app.css` uses for the page's top padding and sticky bars.
The Android `just` recipes copy it over the generated activity.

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
Android project live outside it and `just` copies them in:

- `apps/tauri/android/MainActivity.kt` is Tauri's template plus the
  status bar inset; if a Tauri upgrade changes the template, carry those
  changes into it.
- `apps/tauri/android/signing.gradle` is copied to `gen/android/app/`,
  and a line applying it is added to the end of
  `gen/android/app/build.gradle.kts` if that file does not already
  apply it.

The release keystore is kept outside the repository.
