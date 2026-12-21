//! The only HTTP path to a user's Tandoor: HTTPS, no redirects, JSON only,
//! bounded size, and private addresses only for operator-allowlisted hosts.
use super::Error;
use crate::outbound;
use axum::http::StatusCode;
use reqwest::Url;
use std::sync::OnceLock;

static PRIVATE_HOSTS: OnceLock<Vec<String>> = OnceLock::new();
const MAX_BODY: usize = 2_000_000;

/// `TRACKER_TANDOOR_PRIVATE_HOSTS` lists comma-separated host names that may
/// resolve to private addresses, e.g. split DNS or a LAN-only Tandoor.
pub(crate) fn initialize() {
    let hosts = std::env::var("TRACKER_TANDOOR_PRIVATE_HOSTS").unwrap_or_default();
    let _ = PRIVATE_HOSTS.set(parse_hosts(&hosts));
}

fn normalize_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn parse_hosts(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(normalize_host)
        .filter(|host| !host.is_empty())
        .collect()
}

/// Hosts allowlisted by the server operator's environment.
pub(crate) fn environment_hosts() -> &'static [String] {
    PRIVATE_HOSTS.get().map(Vec::as_slice).unwrap_or_default()
}

pub(crate) fn host_allowed(host: &str, allowed: &[String]) -> bool {
    allowed.contains(&normalize_host(host))
}

/// HTTPS without credentials, query or fragment. The trailing slash lets API
/// paths join below a reverse-proxy prefix such as `/tandoor/`.
pub(crate) fn base_url(raw: &str) -> Result<Url, Error> {
    let raw = raw.trim();
    let mut url = Url::parse(raw).map_err(|_| Error::InvalidUrl)?;
    if raw.len() > 512
        || url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Error::InvalidUrl);
    }
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Ok(url)
}

/// Read-only Tandoor requests by path relative to the base URL. Logic that
/// uses Tandoor depends on this, so tests can supply recorded responses.
pub(crate) trait Api {
    fn get(&self, path: &str) -> impl Future<Output = Result<serde_json::Value, Error>> + Send;
}

pub(crate) struct Client {
    base: Url,
    token: String,
    /// Whether the base host may resolve to private addresses.
    allow_private: bool,
}

impl Client {
    pub(crate) fn new(base: Url, token: String, allow_private: bool) -> Self {
        Self {
            base,
            token,
            allow_private,
        }
    }
}

impl Api for Client {
    async fn get(&self, path: &str) -> Result<serde_json::Value, Error> {
        let url = self.base.join(path).map_err(|_| Error::InvalidUrl)?;
        if url.origin() != self.base.origin() {
            return Err(Error::InvalidUrl);
        }
        let host = url.host_str().ok_or(Error::InvalidUrl)?;
        let port = url.port_or_known_default().ok_or(Error::InvalidUrl)?;
        let addresses = outbound::resolve(host, port, self.allow_private)
            .await
            .map_err(|status| match status {
                StatusCode::BAD_REQUEST => Error::PrivateHost,
                _ => Error::Unreachable,
            })?;
        let response = outbound::pinned_client(host, &addresses)
            .map_err(|_| Error::Unreachable)?
            .get(url)
            .bearer_auth(&self.token)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| Error::Unreachable)?;
        let status = response.status();
        if status.is_redirection() {
            return Err(Error::Redirected);
        }
        match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Error::Unauthorized),
            StatusCode::NOT_FOUND => return Err(Error::NotFound),
            status if !status.is_success() => return Err(Error::Unreachable),
            _ => {}
        }
        let json = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.to_ascii_lowercase().starts_with("application/json"));
        if !json {
            return Err(Error::InvalidResponse);
        }
        let bytes = outbound::read_limited(response, MAX_BODY)
            .await
            .map_err(|_| Error::InvalidResponse)?;
        serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_urls_are_https_without_credentials_and_keep_proxy_prefixes() {
        assert_eq!(
            base_url(" https://recipes.example.com ").unwrap().as_str(),
            "https://recipes.example.com/"
        );
        assert_eq!(
            base_url("https://example.com:8443/tandoor")
                .unwrap()
                .join("api/recipe/1/")
                .unwrap()
                .as_str(),
            "https://example.com:8443/tandoor/api/recipe/1/"
        );
        for raw in [
            "http://recipes.example.com",
            "https://user:pass@recipes.example.com",
            "https://recipes.example.com/?token=1",
            "https://recipes.example.com/#x",
            "recipes.example.com",
        ] {
            assert_eq!(base_url(raw), Err(Error::InvalidUrl), "{raw}");
        }
    }

    #[test]
    fn private_host_allowlist_is_exact_and_case_insensitive() {
        assert_eq!(
            parse_hosts(" Tandoor.LAN. ,, recipes.home "),
            ["tandoor.lan", "recipes.home"]
        );
        let allowed = parse_hosts("tandoor.lan");
        assert!(host_allowed("Tandoor.LAN.", &allowed));
        assert!(!host_allowed("evil.tandoor.lan", &allowed));
    }
}
