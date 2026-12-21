run_prod:
	./target/release/tracker-server --with-pass-cli

build_run_prod:
	cargo build-prod
	just run_prod

# Tauri app (docs/tauri-app.md). Builds compile in the server's
# TRACKER_AUTH_ORIGIN from .env/server.env; an exported TRACKER_APP_URL
# wins. Only that line is read, so no secret reaches Cargo.
export TRACKER_APP_URL := env("TRACKER_APP_URL", `sed -nE 's/^(export )?TRACKER_AUTH_ORIGIN="?([^"]*)"?$/\2/p' .env/server.env 2>/dev/null || true`)

_app_url:
	@test -n "$TRACKER_APP_URL" || { echo 'Set TRACKER_AUTH_ORIGIN in .env/server.env or export TRACKER_APP_URL (docs/tauri-app.md)' >&2; exit 1; }

# Rerun after app_android_init so the Android project gets the icons.

# Generate app icons from the web app's prerendered icon
app_icons:
	cd web && corepack yarn build
	cd apps/tauri && cargo tauri icon ../../web/build/icons/icon-512.png

# tauri::generate_context! embeds the icons, so every build needs them.
_app_icons_present:
	test -f apps/tauri/icons/32x32.png || just app_icons

# Run the app crate's tests
app_test: _app_url _app_icons_present
	cd apps/tauri && cargo test

# Run the desktop app without bundling
app_dev: _app_url _app_icons_present
	cd apps/tauri && cargo tauri dev

# Build the macOS .app and .dmg
app_build_mac: _app_url _app_icons_present
	cd apps/tauri && cargo tauri build --bundles app,dmg

# Quit the app first; the bundle is replaced, not merged.

# Build the macOS app and install it in /Applications
app_install_mac: _app_url _app_icons_present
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
# are copied in: MainActivity (status bar inset) and release signing.
_app_android_overlay:
	@test -d apps/tauri/gen/android || { echo 'Run just app_android_init first' >&2; exit 1; }
	cp apps/tauri/android/MainActivity.kt {{android_activity}}
	cp apps/tauri/android/signing.gradle {{android_app}}/signing.gradle
	grep -qF 'apply(from = "signing.gradle")' {{android_app}}/build.gradle.kts || printf '\napply(from = "signing.gradle")\n' >> {{android_app}}/build.gradle.kts

# The shell's Rust code is tiny and the UI comes from the server, so a
# debug build costs nothing noticeable.

# Build a debug-signed APK for sideloading
app_android_build: _app_url _app_icons_present _app_android_overlay
	cd apps/tauri && cargo tauri android build --debug --apk --target aarch64

# Install the debug APK on the USB-connected phone
app_android_install:
	adb install -r {{android_apk_dir}}/debug/app-universal-debug.apk

# Release signing (docs/tauri-app.md). Android only installs an update
# signed with the same key, so the keystore must be kept and backed up.
export TRACKER_ANDROID_KEYSTORE := env("TRACKER_ANDROID_KEYSTORE", home_directory() / ".android" / "macrotracker-release.jks")
export TRACKER_ANDROID_KEY_ALIAS := env("TRACKER_ANDROID_KEY_ALIAS", "macrotracker")

# Android's versionCode is derived from this, so bump it for each release.
app_version := `sed -nE 's/^[[:space:]]*"version": *"([^"]+)".*/\1/p' apps/tauri/tauri.conf.json`
release_apk := android_apk_dir / "release" / "macro-tracker-" + app_version + ".apk"

# Create the release signing key once (keytool asks for its password)
app_android_keystore:
	@test ! -e "$TRACKER_ANDROID_KEYSTORE" || { echo "$TRACKER_ANDROID_KEYSTORE exists; not overwriting" >&2; exit 1; }
	mkdir -p "$(dirname "$TRACKER_ANDROID_KEYSTORE")"
	keytool -genkeypair -v -keystore "$TRACKER_ANDROID_KEYSTORE" -storetype PKCS12 -keyalg RSA -keysize 4096 -validity 10000 -alias "$TRACKER_ANDROID_KEY_ALIAS" -dname "CN=Macro Tracker"

_app_android_signing:
	@test -f "$TRACKER_ANDROID_KEYSTORE" || { echo "No keystore at $TRACKER_ANDROID_KEYSTORE; run just app_android_keystore" >&2; exit 1; }
	@test -n "${TRACKER_ANDROID_KEYSTORE_PASSWORD:-}" || { echo 'Set TRACKER_ANDROID_KEYSTORE_PASSWORD (docs/tauri-app.md)' >&2; exit 1; }

# The old output is removed so an unsigned build (named
# app-universal-release-unsigned.apk) cannot pass as a signed one.

# Build the signed release APK
app_android_release_build: _app_url _app_icons_present _app_android_overlay _app_android_signing
	rm -rf {{android_apk_dir}}/release
	cd apps/tauri && cargo tauri android build --apk --target aarch64
	cp {{android_apk_dir}}/release/app-universal-release.apk {{release_apk}}

_app_release_unpublished:
	@! gh release view v{{app_version}} >/dev/null 2>&1 || { echo 'v{{app_version}} is already released; bump version in apps/tauri/tauri.conf.json' >&2; exit 1; }

# GitHub creates the tag on the default branch's head, so push first.

# Publish the signed APK as a GitHub release, for Obtainium
app_android_release: _app_release_unpublished app_android_release_build
	gh release create v{{app_version}} {{release_apk}} --title "Macro Tracker {{app_version}}" --generate-notes

# Guide website (site/README.md), served by Cloudflare Workers.

# Preview the guide site as Workers serves it
site_dev:
	cd site && npx wrangler dev

# Deploy the guide site to Cloudflare Workers
site_deploy:
	cd site && npx wrangler deploy
