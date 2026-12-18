run_prod:
	./target/release/tracker-server --with-pass-cli

build_run_prod:
	cargo build-prod
	just run_prod

# Tauri app (docs/tauri-app.md). Builds need TRACKER_APP_URL in the
# environment, e.g. export TRACKER_APP_URL=https://fitness.example.com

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
app_android_init:
	cd apps/tauri && cargo tauri android init

# The shell's Rust code is tiny and the UI comes from the server, so a
# debug build costs nothing noticeable.

# Build a debug-signed APK for sideloading
app_android_build: _app_icons_present
	cd apps/tauri && cargo tauri android build --debug --apk --target aarch64

# Install the debug APK on the USB-connected phone
app_android_install:
	adb install -r apps/tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
