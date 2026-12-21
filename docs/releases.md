# Releases

One GitHub release, tagged `v<version>`, carries everything people
install without cloning the repository:

| Asset | Built by | Installed with |
| --- | --- | --- |
| `macro-tracker-<version>.apk` | `just app_android_release`, on your Mac | Obtainium (`docs/tauri-app.md`) |
| `macro-tracker-<version>-universal.dmg` | `.github/workflows/release.yml` | `brew install --cask arnold-c/tap/macro-tracker` |
| `macro-tracker-server-<version>-<platform>.tar.gz` | `.github/workflows/release.yml` | `brew install arnold-c/tap/macro-tracker-server`, or a download (install guide) |
| `SHA256SUMS.txt` | `.github/workflows/release.yml` | checksums of the workflow's assets |

The server archives exist for `darwin-arm64`, `darwin-x64`,
`linux-x64` and `linux-arm64`. Each holds `tracker-server`, with the web
app embedded, and `tracker-import`. The Linux builds run on glibc 2.35
or newer (Ubuntu 22.04, Debian 12).

`version` in `apps/tauri/tauri.conf.json` is the release version for
all of them. The workflow fails if the tag doesn't match it.

## One-time setup

- **Repository:** public, so Homebrew and Obtainium can download the
  assets without a token.
- **`HOMEBREW_TAP_TOKEN` secret** in this repository: a fine-grained
  token with **Contents: Read and write** on `arnold-c/homebrew-tap`.
  Without it, the workflow skips the tap with a warning; the rendered
  cask and formula are still uploaded as the run's `homebrew` artifact.
  Set the `HOMEBREW_TAP_REPO` repository variable to use another tap.
- **Android signing key:** `just app_android_keystore`, backed up with
  its password (`docs/tauri-app.md`, Publish a release).
- **`.github/workflows/release.yml` on `main`:** GitHub runs the copy
  of the workflow in the tagged commit.

## Each release

1. Bump `version` in `apps/tauri/tauri.conf.json`. Android derives its
   `versionCode` from it and rejects an update whose code is not
   higher.
2. Push to `main`. GitHub creates the tag on the default branch's head.
3. Build the APK and publish the release:

   ```sh
   pass-cli run --env-file .env/android.env -- just app_android_release
   ```

   Publishing starts the workflow. To run the Android build and the
   workflow side by side, create the release first; the recipe then
   uploads the APK to it:

   ```sh
   gh release create v<version> --title "Macro Tracker <version>" --generate-notes
   pass-cli run --env-file .env/android.env -- just app_android_release
   ```

4. Follow the workflow with `gh run watch` (about 20–30 minutes).

For a release made another way, or to rebuild after fixing the
workflow, run it by hand; it replaces the assets and updates the tap:

```sh
gh workflow run release.yml -f tag=v<version>
```

If no release exists for that tag yet, the workflow creates one.

## What the workflow does

`.github/workflows/release.yml` runs when a release is published:

1. **version:** checks the tag against `apps/tauri/tauri.conf.json`.
2. **test:** `cargo test --workspace --locked`.
3. **build-macos-app:** generates icons, runs `just app_test` and
   builds the universal `.dmg` with `just app_mac_release_build`, which
   has no built-in server (ADR 0013).
4. **build-server:** for each platform, on a native runner (Linux on
   Ubuntu 22.04), builds `tracker-server --features web` and
   `tracker-import`. Except for `darwin-x64`, which is cross-compiled,
   it starts the server on a scratch database and checks that it serves
   the embedded web app.
5. **publish:** attaches the `.dmg`, server archives and
   `SHA256SUMS.txt` to the release, then fills in the templates in
   `packaging/homebrew/` with `packaging/homebrew/render.sh`.
6. **update-homebrew-tap:** commits `Casks/macro-tracker.rb` and
   `Formula/macro-tracker-server.rb` to the tap. Prerelease tags
   (`v1.2.0-beta.1`) skip this step.

To check the Homebrew files without a release, render them from a
folder holding the release's `.dmg` and server archives:

```sh
bash packaging/homebrew/render.sh 0.1.0 arnold-c/macrotracker assets out
```

## The server formula

`brew install arnold-c/tap/macro-tracker-server` installs:

- `tracker-server` and `tracker-import`;
- `macro-tracker-server`, which loads
  `$(brew --prefix)/etc/macro-tracker/server.env` and runs
  `tracker-server` (or a maintenance command such as `backup`) from
  `$(brew --prefix)/var/macro-tracker/`. `brew services` runs it, with
  its log in `$(brew --prefix)/var/log/macro-tracker-server.log`.

The first install creates `server.env` (mode 600) with
`TRACKER_DATABASE` and `TRACKER_LISTEN` set and the other settings
commented out. Upgrades keep it. Set `MACRO_TRACKER_CONFIG` to use
another settings file.
