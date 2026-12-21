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
app_android_init: && _app_android_activity
	cd apps/tauri && cargo tauri android init

android_activity := "apps/tauri/gen/android/app/src/main/java/io/github/arnoldc/macrotracker/MainActivity.kt"

# gen/android is generated, so our MainActivity (status bar inset) is kept
# in apps/tauri/android and copied over the template's.
_app_android_activity:
	@test -d apps/tauri/gen/android || { echo 'Run just app_android_init first' >&2; exit 1; }
	cp apps/tauri/android/MainActivity.kt {{android_activity}}

# The shell's Rust code is tiny and the UI comes from the server, so a
# debug build costs nothing noticeable.

# Build a debug-signed APK for sideloading
app_android_build: _app_url _app_icons_present _app_android_activity
	cd apps/tauri && cargo tauri android build --debug --apk --target aarch64

# Install the debug APK on the USB-connected phone
app_android_install:
	adb install -r apps/tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk

# Guide website (site/README.md), served by Cloudflare Workers.

# Preview the guide site as Workers serves it
site_dev:
	cd site && npx wrangler dev

# Deploy the guide site to Cloudflare Workers
site_deploy:
	cd site && npx wrangler deploy
