# Releases

A release is one command, run after merging into `main` and pushing it:

```sh
just release 0.1.2
```

The tag is the version. GitHub Actions then builds every asset from the
tagged commit and attaches it to the `v0.1.2` release:

| Asset | Installed with |
| --- | --- |
| `macro-tracker-<version>.apk` | Obtainium (`docs/tauri-app.md`) |
| `macro-tracker-<version>-universal.dmg` | `brew install --cask arnold-c/tap/macro-tracker` |
| `macro-tracker-server-<version>-<platform>.tar.gz` | `brew install arnold-c/tap/macro-tracker-server`, or a download (install guide) |
| `SHA256SUMS.txt` | checksums of the assets above |

The server archives exist for `darwin-arm64`, `darwin-x64`,
`linux-x64` and `linux-arm64`. Each holds `tracker-server`, with the web
app embedded, and `tracker-import`. The Linux builds run on glibc 2.35
or newer (Ubuntu 22.04, Debian 12).

## `just release`

`just release X.Y.Z`:

1. checks with `packaging/release-version.sh` that the version is
   `X.Y.Z` and newer than every other release. Android derives its
   `versionCode` from it and refuses an update whose code is not
   higher;
2. stops if `vX.Y.Z` already exists;
3. stops unless local `main` matches `main@origin`, so the release is
   built from exactly what you pushed. Push (`jj git push`) or fetch
   first;
4. runs `gh release create vX.Y.Z --target <main's commit>
   --generate-notes`. GitHub creates the tag on that commit, and
   publishing the release starts the workflow.

Follow the workflow with `gh run watch` (about 20–30 minutes). Creating
the release in the GitHub UI (**Draft a new release**, tag `vX.Y.Z` on
`main`) works the same way, without the local checks; the workflow
checks the version again.

The version in `apps/tauri/tauri.conf.json` is only for local builds;
releases replace it with the tag's version. Nothing needs bumping
before a release.

To rebuild the newest release's assets, for example after fixing the
workflow, run it by hand. It replaces the assets and updates the tap.
Older releases can't be rebuilt, since the version check requires the
newest version:

```sh
gh workflow run release.yml -f tag=vX.Y.Z
```

A published release runs the `release.yml` in the tagged commit; a
manual run uses the one on `main`. Either way, everything else
(`Justfile`, `packaging/`, the code) comes from the tagged commit, so a
fix outside `release.yml` needs a new release.

## One-time setup

Repository secrets and variables, in **Settings → Secrets and
variables → Actions**:

| Name | Kind | Value |
| --- | --- | --- |
| `ANDROID_KEYSTORE_BASE64` | secret | The release keystore, base64-encoded: `base64 -i ~/.android/macrotracker-release.jks \| pbcopy` |
| `ANDROID_KEYSTORE_PASSWORD` | secret | Its password |
| `ANDROID_KEY_ALIAS` | variable, optional | The key's alias, if not `macrotracker` |
| `ANDROID_CERT_SHA256` | variable, optional | The key's SHA-256 fingerprint (see below), so the workflow fails if the APK is signed with another key |
| `HOMEBREW_TAP_TOKEN` | secret | A fine-grained token with **Contents: Read and write** on `arnold-c/homebrew-tap` |
| `HOMEBREW_TAP_REPO` | variable, optional | Another tap than `arnold-c/homebrew-tap` |

Every release must be signed with the same Android key, or phones refuse
the update. Keep your own backup of the keystore and its password; the
secret can't be read back. To find the fingerprint for
`ANDROID_CERT_SHA256`:

```sh
keytool -list -v -keystore ~/.android/macrotracker-release.jks | grep SHA256
```

Without `HOMEBREW_TAP_TOKEN`, the workflow skips the tap with a warning;
the rendered cask and formula are still uploaded as the run's
`homebrew` artifact.

## What the workflow does

`.github/workflows/release.yml` runs when a release is published:

1. **version:** checks the tag with `packaging/release-version.sh`.
2. **test:** `cargo test --workspace --locked`.
3. **build-android:** restores the keystore from the secrets, creates
   the Android project (`just app_android_init`, `just app_icons`), sets
   the version from the tag (`just app_set_version`), builds the signed
   arm64 APK with `just app_android_release_build` and checks its
   signature with `apksigner`.
4. **build-macos-app:** generates icons, runs `just app_test`, sets the
   version and builds the universal `.dmg` with
   `just app_mac_release_build`.
5. **build-server:** for each platform, on a native runner (Linux on
   Ubuntu 22.04), builds `tracker-server --features web` and
   `tracker-import`. Except for `darwin-x64`, which is cross-compiled,
   it starts the server on a scratch database and checks that it serves
   the embedded web app.
6. **publish:** attaches the APK, `.dmg`, server archives and
   `SHA256SUMS.txt` to the release, then fills in the templates in
   `packaging/homebrew/` with `packaging/homebrew/render.sh`.
7. **update-homebrew-tap:** commits `Casks/macro-tracker.rb` and
   `Formula/macro-tracker-server.rb` to the tap.

Neither app release has a built-in server (ADR 0013).

To check the Homebrew files without a release, render them from a
folder holding the release's `.dmg` and server archives:

```sh
bash packaging/homebrew/render.sh 0.1.2 arnold-c/macrotracker assets out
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

To take secrets from a password manager or the keychain rather than
`server.env`, add an executable launch hook at
`$(brew --prefix)/etc/macro-tracker/launch`, or point
`MACRO_TRACKER_LAUNCH` (which may be set in `server.env`) at one. The
wrapper loads `server.env`, then starts the server as
`launch /path/to/tracker-server`. The hook sets its variables and ends
with `exec "$@"`, so they override `server.env`. Maintenance commands
such as `backup` skip it, and a hook that is not executable stops
startup. `brew services` puts Homebrew's `bin` on `PATH`, so hooks can
call tools that Homebrew installed. For example:

```sh
#!/bin/sh
# Proton Pass: secrets.env holds pass:// references.
exec pass-cli run --env-file "$(brew --prefix)/etc/macro-tracker/secrets.env" -- "$@"
```

```sh
#!/bin/sh
# macOS keychain: security add-generic-password -s macro-tracker-ai -a "$USER" -w
TRACKER_AI_API_KEY="$(security find-generic-password -s macro-tracker-ai -w)" || exit 1
export TRACKER_AI_API_KEY
exec "$@"
```

With an AI vault, keys come from the vault, so supply
`TRACKER_AI_VAULT_KEY` from the hook instead of `TRACKER_AI_API_KEY`
(ADR 0006). Restart the service after changing the hook.
