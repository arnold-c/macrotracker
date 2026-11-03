//! Embedded static frontend hosting; unknown API paths never fall through.
use axum::http::StatusCode;

#[cfg(feature = "web")]
#[derive(rust_embed::RustEmbed)]
#[folder = "../../web/build/"]
struct WebAssets;

// Feature tests discover the hashed scanner asset without exposing the embed
// implementation or assuming a build-specific filename.
#[cfg(all(test, feature = "web"))]
pub(crate) fn scanner_wasm_path() -> Option<String> {
    WebAssets::iter()
        .find(|name| name.ends_with(".wasm"))
        .map(|name| name.into_owned())
}

#[cfg(feature = "web")]
pub(crate) async fn frontend(uri: axum::http::Uri) -> axum::response::Response {
    use axum::{http::header, response::IntoResponse};
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let asset = if path.is_empty() { "index.html" } else { path };
    let found = WebAssets::get(asset);
    // The static adapter generates one HTML entry point; client-side
    // navigation owns paths without an extension, not missing assets.
    let (name, file) = match found {
        Some(file) => (asset, file),
        None if !asset.contains('.') => match WebAssets::get("index.html") {
            Some(file) => ("index.html", file),
            None => return StatusCode::NOT_FOUND.into_response(),
        },
        None => return StatusCode::NOT_FOUND.into_response(),
    };
    let mime = if name.ends_with(".js") {
        "text/javascript"
    } else if name.ends_with(".css") {
        "text/css"
    } else if name.ends_with(".webmanifest") {
        "application/manifest+json"
    } else if name.ends_with(".json") {
        "application/json"
    } else if name.ends_with(".svg") {
        "image/svg+xml"
    } else if name.ends_with(".png") {
        "image/png"
    } else if name.ends_with(".ico") {
        "image/x-icon"
    } else if name.ends_with(".wasm") {
        "application/wasm"
    } else if name.ends_with(".woff2") {
        "font/woff2"
    } else {
        "text/html; charset=utf-8"
    };
    let cache = if name.starts_with("_app/immutable/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache)],
        file.data.into_owned(),
    )
        .into_response()
}
