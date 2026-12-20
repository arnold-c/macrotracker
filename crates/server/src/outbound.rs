//! Outbound HTTP to user-supplied hosts. DNS answers are validated once and
//! pinned, with no proxy or redirects, so a later lookup cannot rebind the
//! request to a private network.
use axum::http::StatusCode;
use std::net::{IpAddr, SocketAddr};

pub(crate) fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_broadcast()
                && !v.is_unspecified()
                && !v.is_multicast()
                && !v.is_documentation()
                && v.octets()[0] != 0
                && v.octets()[0] < 224
                && !(v.octets()[0] == 100 && (64..=127).contains(&v.octets()[1]))
                && !(v.octets()[0] == 198 && (18..=19).contains(&v.octets()[1]))
        }
        IpAddr::V6(v) => {
            !v.is_loopback()
                && !v.is_unspecified()
                && !v.is_multicast()
                && !v.is_unique_local()
                && !v.is_unicast_link_local()
                && v.to_ipv4_mapped().is_none()
        }
    }
}

/// Every answer must be public; one private answer rejects the host.
pub(crate) async fn resolve_public(host: &str, port: u16) -> Result<Vec<SocketAddr>, StatusCode> {
    resolve(host, port, false).await
}

/// `allow_private` is only for hosts an operator explicitly trusts.
/// A private answer otherwise rejects the host with `BAD_REQUEST`.
pub(crate) async fn resolve(
    host: &str,
    port: u16,
    allow_private: bool,
) -> Result<Vec<SocketAddr>, StatusCode> {
    let addresses: Vec<_> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
        .collect();
    if addresses.is_empty() {
        return Err(StatusCode::BAD_GATEWAY);
    }
    if !allow_private && addresses.iter().any(|a| !public_ip(a.ip())) {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(addresses)
}

/// A client that can only connect to the validated addresses for `host`.
pub(crate) fn pinned_client(
    host: &str,
    addresses: &[SocketAddr],
) -> Result<reqwest::Client, StatusCode> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, addresses)
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| StatusCode::BAD_GATEWAY)
}

/// The body of a response, refusing anything larger than `limit` bytes.
pub(crate) async fn read_limited(
    mut response: reqwest::Response,
    limit: usize,
) -> Result<Vec<u8>, StatusCode> {
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
    {
        if bytes.len() + chunk.len() > limit {
            return Err(StatusCode::BAD_GATEWAY);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::public_ip;
    #[test]
    fn rejects_private_addresses() {
        assert!(!public_ip("127.0.0.1".parse().unwrap()));
        assert!(!public_ip("::ffff:127.0.0.1".parse().unwrap()));
        assert!(!public_ip("169.254.169.254".parse().unwrap()));
        assert!(!public_ip("10.0.0.1".parse().unwrap()));
        assert!(public_ip("8.8.8.8".parse().unwrap()));
    }
}
