//! The server origin the app window opens (ADR 0011).

use tauri::Url;

/// Set when building the app; see docs/tauri-app.md.
pub const CONFIGURED: &str = env!(
    "TRACKER_APP_URL",
    "Set TRACKER_APP_URL to the server's HTTPS origin, e.g. https://fitness.example.com (see docs/tauri-app.md)"
);

/// Parses an origin with the same rule as the server's
/// `TRACKER_AUTH_ORIGIN`: HTTPS without a path, or loopback HTTP for
/// local development.
pub fn origin(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|error| format!("TRACKER_APP_URL is not a URL: {error}"))?;
    let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    let scheme_allowed = url.scheme() == "https" || (url.scheme() == "http" && loopback);
    let bare_origin = url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none();
    if scheme_allowed && bare_origin {
        Ok(url)
    } else {
        Err("TRACKER_APP_URL must be an HTTPS origin without a path; HTTP is loopback-only".into())
    }
}

#[cfg(test)]
mod tests {
    use super::origin;

    #[test]
    fn accepts_https_and_loopback_http_origins() {
        for raw in [
            "https://fitness.example.com",
            "https://fitness.example.com/",
            "https://fitness.example.com:8443",
            "http://127.0.0.1:3001",
            "http://localhost:3001/",
            "http://[::1]:3001",
        ] {
            assert!(origin(raw).is_ok(), "{raw}");
        }
    }

    #[test]
    fn rejects_other_urls() {
        for raw in [
            "",
            "fitness.example.com",
            "http://fitness.example.com",
            "http://192.168.1.10:3001",
            "https://fitness.example.com/diary",
            "https://fitness.example.com/?next=diary",
            "https://fitness.example.com/#diary",
            "https://user:secret@fitness.example.com",
            "file:///index.html",
        ] {
            assert!(origin(raw).is_err(), "{raw}");
        }
    }
}
