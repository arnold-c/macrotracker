run_prod:
	./target/release/tracker-server --with-pass-cli

build_run_prod:
	cargo build-prod
	just run_prod

# Tauri app (docs/tauri-app.md). Development builds open the server's
# TRACKER_AUTH_ORIGIN from .env/server.env without asking; an exported
# TRACKER_APP_URL wins, and an empty one builds the app that asks for a
# server. Only that line is read, so no secret reaches Cargo.
export TRACKER_APP_URL := env("TRACKER_APP_URL", `sed -nE 's/^(export )?TRACKER_AUTH_ORIGIN="?([^"]*)"?$/\2/p' .env/server.env 2>/dev/null || true`)

# Rerun after app_android_init so the Android project gets the icons.

# Generate app icons from the web app's prerendered icon
app_icons:
	cd web && corepack yarn build
	cd apps/tauri && cargo tauri icon ../../web/build/icons/icon-512.png

# tauri::generate_context! embeds the icons, so every build needs them.
_app_icons_present:
	test -f apps/tauri/icons/32x32.png || just app_icons

# Run the app crate's tests
app_test: _app_icons_present
	cd apps/tauri && cargo test

# Run the desktop app without bundling
app_dev: _app_icons_present
	cd apps/tauri && cargo tauri dev

# Build the macOS .app and .dmg
app_build_mac: _app_icons_present
	cd apps/tauri && cargo tauri build --bundles app,dmg

# Quit the app first; the bundle is replaced, not merged.

# Build the macOS app and install it in /Applications
app_install_mac: _app_icons_present
	cd apps/tauri && cargo tauri build --bundles app
	rm -rf "/Applications/Macro Tracker.app"
	ditto "apps/tauri/target/release/bundle/macos/Macro Tracker.app" "/Applications/Macro Tracker.app"

# Create the Android project in apps/tauri/gen/android
app_android_init: && _app_android_overlay
	cd apps/tauri && cargo tauri android init

android_app := "apps/tauri/gen/android/app"
android_activity := android_app / "src/main/java/io/github/arnoldc/macrotracker/MainActivity.kt"
android_apk_dir := android_app / "build/outputs/apk/universal"

# gen/android is generated, so our changes live in apps/tauri/android and
# are copied in: MainActivity (status bar inset), release signing and the
# R8 rules that keep the release barcode scanner working.
_app_android_overlay:
	@test -d apps/tauri/gen/android || { echo 'Run just app_android_init first' >&2; exit 1; }
	cp apps/tauri/android/MainActivity.kt {{android_activity}}
	cp apps/tauri/android/signing.gradle {{android_app}}/signing.gradle
	cp apps/tauri/android/barcode-scanner.pro {{android_app}}/barcode-scanner.pro
	@grep -qF '*.pro' {{android_app}}/build.gradle.kts || { echo 'gen/android/app/build.gradle.kts no longer applies *.pro files; apply barcode-scanner.pro another way' >&2; exit 1; }
	grep -qF 'apply(from = "signing.gradle")' {{android_app}}/build.gradle.kts || printf '\napply(from = "signing.gradle")\n' >> {{android_app}}/build.gradle.kts

# The shell's Rust code is tiny and the UI comes from the server, so a
# debug build costs nothing noticeable.

# Build a debug-signed APK for sideloading
app_android_build: _app_icons_present _app_android_overlay
	cd apps/tauri && cargo tauri android build --debug --apk --target aarch64

# Install the debug APK on the USB-connected phone
app_android_install:
	adb install -r {{android_apk_dir}}/debug/app-universal-debug.apk

# Release signing (docs/tauri-app.md). Android only installs an update
# signed with the same key, so the keystore must be kept and backed up.
export TRACKER_ANDROID_KEYSTORE := env("TRACKER_ANDROID_KEYSTORE", home_directory() / ".android" / "macrotracker-release.jks")
export TRACKER_ANDROID_KEY_ALIAS := env("TRACKER_ANDROID_KEY_ALIAS", "macrotracker")

# Android's versionCode is derived from this. Releases set it from the
# tag (just release, docs/releases.md); in the repository it stays at the
# last release, for local builds.
app_version := `sed -nE 's/^[[:space:]]*"version": *"([^"]+)".*/\1/p' apps/tauri/tauri.conf.json`
release_apk_name := "macro-tracker-" + app_version + ".apk"
release_apk := android_apk_dir / "release" / release_apk_name

# Create the release signing key once (keytool asks for its password)
app_android_keystore:
	@test ! -e "$TRACKER_ANDROID_KEYSTORE" || { echo "$TRACKER_ANDROID_KEYSTORE exists; not overwriting" >&2; exit 1; }
	mkdir -p "$(dirname "$TRACKER_ANDROID_KEYSTORE")"
	keytool -genkeypair -v -keystore "$TRACKER_ANDROID_KEYSTORE" -storetype PKCS12 -keyalg RSA -keysize 4096 -validity 10000 -alias "$TRACKER_ANDROID_KEY_ALIAS" -dname "CN=Macro Tracker"

_app_android_signing:
	@test -f "$TRACKER_ANDROID_KEYSTORE" || { echo "No keystore at $TRACKER_ANDROID_KEYSTORE; run just app_android_keystore" >&2; exit 1; }
	@test -n "${TRACKER_ANDROID_KEYSTORE_PASSWORD:-}" || { echo 'Set TRACKER_ANDROID_KEYSTORE_PASSWORD (docs/tauri-app.md)' >&2; exit 1; }

# Releases have no built-in server, so anyone can connect them to their
# own. The old output is removed so an unsigned build (named
# app-universal-release-unsigned.apk) cannot pass as a signed one.

# Build the signed release APK
app_android_release_build: _app_icons_present _app_android_overlay _app_android_signing
	rm -rf {{android_apk_dir}}/release
	cd apps/tauri && TRACKER_APP_URL= cargo tauri android build --apk --target aarch64
	cp {{android_apk_dir}}/release/app-universal-release.apk {{release_apk}}

# Write a version into tauri.conf.json (release builds, local test builds)
app_set_version version:
	sed -i.bak -E 's/^([[:space:]]*"version": *")[^"]+(".*)$/\1{{version}}\2/' apps/tauri/tauri.conf.json
	rm apps/tauri/tauri.conf.json.bak
	@grep -qF '"version": "{{version}}"' apps/tauri/tauri.conf.json || { echo 'Could not set the version in apps/tauri/tauri.conf.json' >&2; exit 1; }

mac_dmg_dir := "apps/tauri/target/universal-apple-darwin/release/bundle/dmg"
release_dmg := "apps/tauri/target/macro-tracker-" + app_version + "-universal.dmg"

# Like the APK, the release .dmg has no built-in server. CI runs this
# (release.yml); it needs the aarch64- and x86_64-apple-darwin
# Rust targets.

# Build the universal macOS .dmg for a release
app_mac_release_build: _app_icons_present
	rm -rf {{mac_dmg_dir}}
	cd apps/tauri && TRACKER_APP_URL= cargo tauri build --target universal-apple-darwin --bundles dmg
	cp {{mac_dmg_dir}}/*.dmg {{release_dmg}}

# Releases (docs/releases.md). gh would otherwise find the repository
# from a git checkout, which jj workspaces lack.
export GH_REPO := env("GH_REPO", "arnold-c/macrotracker")

# The tag goes on local main's commit, which must match main@origin, so
# the release is built from exactly what was pushed. Publishing starts
# .github/workflows/release.yml, which builds and attaches every asset.

# Publish release v<version> from the pushed main
release version:
	bash packaging/release-version.sh {{version}}
	@! gh release view v{{version}} >/dev/null 2>&1 || { echo 'v{{version}} already exists' >&2; exit 1; }
	@main="$(jj log --no-graph -r main -T commit_id)"; pushed="$(jj log --no-graph -r main@origin -T commit_id)"; test "$main" = "$pushed" || { echo 'main differs from main@origin: push it (jj git push) or fetch first' >&2; exit 1; }; gh release create v{{version}} --target "$main" --title "Macro Tracker {{version}}" --generate-notes

# Guide website (site/README.md), served by Cloudflare Workers.

# Preview the guide site as Workers serves it
site_dev:
	cd site && npx wrangler dev

# Deploy the guide site to Cloudflare Workers
site_deploy:
	cd site && npx wrangler deploy
