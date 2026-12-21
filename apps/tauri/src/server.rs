//! The server origin the app window opens (ADR 0011, ADR 0013).

use tauri::Url;

/// Optional server built into the app; see docs/tauri-app.md. Without
/// it, the app asks for a server on first launch.
const BUILT_IN: Option<&str> = option_env!("TRACKER_APP_URL");

/// The built-in server, if any. An empty `TRACKER_APP_URL` means none
/// (release builds); a malformed one is an error, not ignored.
pub fn built_in() -> Result<Option<Url>, String> {
    optional_origin(BUILT_IN)
}

fn optional_origin(raw: Option<&str>) -> Result<Option<Url>, String> {
    raw.filter(|raw| !raw.trim().is_empty())
        .map(origin)
        .transpose()
}

/// Parses what a person typed or scanned: an origin, with `https://`
/// assumed when no scheme is given.
pub fn from_input(raw: &str) -> Result<Url, String> {
    let raw = raw.trim();
    if raw.contains("://") {
        origin(raw)
    } else {
        origin(&format!("https://{raw}"))
    }
}

/// Parses an origin with the same rule as the server's
/// `TRACKER_AUTH_ORIGIN`: HTTPS without a path, or loopback HTTP for
/// local development.
pub fn origin(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|error| format!("Not a server address: {error}"))?;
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
        Err("The server address must be an HTTPS origin without a path, such as https://fitness.example.com; HTTP is only for localhost".into())
    }
}

#[cfg(test)]
mod tests {
    use super::{from_input, optional_origin, origin};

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

    #[test]
    fn an_unset_or_empty_built_in_server_means_none() {
        assert_eq!(optional_origin(None), Ok(None));
        assert_eq!(optional_origin(Some("")), Ok(None));
        assert_eq!(
            optional_origin(Some("https://fitness.example.com")),
            Ok(Some("https://fitness.example.com".parse().unwrap()))
        );
        assert!(optional_origin(Some("fitness.example.com")).is_err());
    }

    #[test]
    fn input_without_a_scheme_is_https() {
        for (raw, expected) in [
            ("fitness.example.com", "https://fitness.example.com/"),
            ("  Fitness.Example.com/ ", "https://fitness.example.com/"),
            (
                "https://fitness.example.com",
                "https://fitness.example.com/",
            ),
            ("http://localhost:3001", "http://localhost:3001/"),
        ] {
            assert_eq!(from_input(raw).unwrap().as_str(), expected, "{raw}");
        }
        for raw in [
            "",
            "http://fitness.example.com",
            "fitness.example.com/diary",
        ] {
            assert!(from_input(raw).is_err(), "{raw}");
        }
    }
}
