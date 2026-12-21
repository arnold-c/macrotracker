//! Native features offered to the pages (ADR 0011, ADR 0013). Only the
//! bundled setup page and the chosen server's origin may call them, and
//! pages learn which exist from `window.__TRACKER_NATIVE__` (read by
//! web/src/lib/ui/native-shell.ts).

use tauri::{Builder, Manager, Url, Wry};

/// Runs before each page loads. The barcode plugin exists on mobile only;
/// macOS keeps the web scanner. `changeServer` tells the server's pages
/// that navigating to [`crate::CHANGE_SERVER_URL`] reopens the setup page.
pub const ADVERTISEMENT: &str = if cfg!(mobile) {
    "window.__TRACKER_NATIVE__ = Object.freeze({ barcode: true, changeServer: true });"
} else {
    "window.__TRACKER_NATIVE__ = Object.freeze({ barcode: false, changeServer: true });"
};

#[cfg(mobile)]
pub fn register(builder: Builder<Wry>) -> Builder<Wry> {
    builder.plugin(tauri_plugin_barcode_scanner::init())
}

#[cfg(desktop)]
pub fn register(builder: Builder<Wry>) -> Builder<Wry> {
    builder
}

/// Grants the native plugins to the bundled setup page in `window`, which
/// scans a server's QR code.
#[cfg(mobile)]
pub fn grant_setup(manager: &impl Manager<Wry>, window: &str) -> tauri::Result<()> {
    manager.add_capability(
        tauri::ipc::CapabilityBuilder::new("setup-page-native")
            .window(window)
            .permission("barcode-scanner:default"),
    )
}

#[cfg(desktop)]
pub fn grant_setup(_manager: &impl Manager<Wry>, _window: &str) -> tauri::Result<()> {
    Ok(())
}

/// Grants the native plugins to pages from `origin` in `window` only.
/// A grant lasts until the app quits, even after switching servers.
#[cfg(mobile)]
pub fn grant_server(manager: &impl Manager<Wry>, origin: &Url, window: &str) -> tauri::Result<()> {
    let pattern = remote_pattern(origin);
    manager.add_capability(
        tauri::ipc::CapabilityBuilder::new(format!("server-native:{pattern}"))
            .local(false)
            .remote(pattern)
            .window(window)
            .permission("barcode-scanner:default"),
    )
}

#[cfg(desktop)]
pub fn grant_server(
    _manager: &impl Manager<Wry>,
    _origin: &Url,
    _window: &str,
) -> tauri::Result<()> {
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
