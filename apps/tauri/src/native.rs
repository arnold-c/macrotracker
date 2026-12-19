//! Native features offered to the hosted pages (ADR 0011). Only the server
//! origin may call them, and pages learn which exist from
//! `window.__TRACKER_NATIVE__` (read by web/src/lib/foods/native-barcode.ts).

use tauri::{App, Builder, Url, Wry};

/// Runs before each page loads. The barcode plugin exists on mobile only;
/// macOS keeps the web scanner.
pub const ADVERTISEMENT: &str = if cfg!(mobile) {
    "window.__TRACKER_NATIVE__ = Object.freeze({ barcode: true });"
} else {
    "window.__TRACKER_NATIVE__ = Object.freeze({ barcode: false });"
};

#[cfg(mobile)]
pub fn register(builder: Builder<Wry>) -> Builder<Wry> {
    builder.plugin(tauri_plugin_barcode_scanner::init())
}

#[cfg(desktop)]
pub fn register(builder: Builder<Wry>) -> Builder<Wry> {
    builder
}

/// Grants the native plugins to pages from `origin` in `window` only.
#[cfg(mobile)]
pub fn grant(app: &App, origin: &Url, window: &str) -> tauri::Result<()> {
    use tauri::Manager;
    app.add_capability(
        tauri::ipc::CapabilityBuilder::new("hosted-origin-native")
            .remote(remote_pattern(origin))
            .window(window)
            .permission("barcode-scanner:default"),
    )
}

#[cfg(desktop)]
pub fn grant(_app: &App, _origin: &Url, _window: &str) -> tauri::Result<()> {
    Ok(())
}

/// Every page on the origin, and nothing on any other origin.
#[cfg_attr(desktop, allow(dead_code))]
fn remote_pattern(origin: &Url) -> String {
    format!("{}/*", origin.origin().ascii_serialization())
}

#[cfg(test)]
mod tests {
    use super::remote_pattern;
    use tauri::Url;

    #[test]
    fn remote_pattern_covers_only_the_origin() {
        for (raw, pattern) in [
            (
                "https://fitness.example.com/",
                "https://fitness.example.com/*",
            ),
            (
                "https://fitness.example.com:8443",
                "https://fitness.example.com:8443/*",
            ),
            ("http://127.0.0.1:3001", "http://127.0.0.1:3001/*"),
        ] {
            assert_eq!(remote_pattern(&Url::parse(raw).unwrap()), pattern);
        }
    }
}
