//! Per-user Tandoor connection (ADR 0012, `plan-tandoor.md`). Requests use
//! the user's own read token; responses only ever become reviewed proposals.
mod client;
mod token;

use crate::{AppState, Owner};
use axum::{
    Json, Router,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use client::{Api, Client};
use serde::{Deserialize, Serialize};
use tracker_db::tandoor::{self as store, TandoorConnection};

pub(crate) fn initialize() -> std::io::Result<()> {
    client::initialize();
    token::initialize()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Unavailable,
    InvalidUrl,
    InvalidToken,
    PrivateHost,
    Unauthorized,
    NotFound,
    Redirected,
    Unreachable,
    InvalidResponse,
    Database(StatusCode),
}

impl Error {
    fn status(self) -> StatusCode {
        match self {
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::InvalidUrl | Self::InvalidToken | Self::PrivateHost | Self::Unauthorized => {
                StatusCode::BAD_REQUEST
            }
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Redirected | Self::Unreachable | Self::InvalidResponse => StatusCode::BAD_GATEWAY,
            Self::Database(status) => status,
        }
    }

    /// Shown to the user, and stored as the watcher's last check error.
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Unavailable => {
                "Tandoor connections need the server's TRACKER_AI_VAULT_KEY to store tokens securely."
            }
            Self::InvalidUrl => {
                "Enter the HTTPS address of your Tandoor, without login details, a query or a fragment."
            }
            Self::InvalidToken => "Enter a Tandoor API token.",
            Self::PrivateHost => {
                "This Tandoor address resolves to a private network. An administrator must add its host name to TRACKER_TANDOOR_PRIVATE_HOSTS."
            }
            Self::Unauthorized => "Tandoor rejected the API token. Check that it has read access.",
            Self::NotFound => "Tandoor has no such recipe.",
            Self::Redirected => {
                "Tandoor redirected the request. Use the final HTTPS address shown in your browser."
            }
            Self::Unreachable => "Could not reach Tandoor.",
            Self::InvalidResponse => "Tandoor returned an unexpected response.",
            Self::Database(_) => "Could not read or save Tandoor data.",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "tandoor_unavailable",
            Self::InvalidUrl => "tandoor_invalid_url",
            Self::InvalidToken => "tandoor_invalid_token",
            Self::PrivateHost => "tandoor_private_host",
            Self::Unauthorized => "tandoor_unauthorized",
            Self::NotFound => "tandoor_not_found",
            Self::Redirected => "tandoor_redirected",
            Self::Unreachable => "tandoor_unreachable",
            Self::InvalidResponse => "tandoor_invalid_response",
            Self::Database(_) => "tandoor_storage",
        }
    }
}

impl From<StatusCode> for Error {
    fn from(status: StatusCode) -> Self {
        Self::Database(status)
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (
            self.status(),
            Json(serde_json::json!({"code": self.code(), "message": self.message()})),
        )
            .into_response()
    }
}

/// Never includes the token, sealed or otherwise.
#[derive(Serialize)]
struct Status {
    available: bool,
    connected: bool,
    base_url: Option<String>,
    watch: bool,
    checked_at: Option<String>,
    check_error: String,
}

fn status_of(saved: Option<TandoorConnection>) -> Status {
    Status {
        available: token::available(),
        connected: saved.is_some(),
        watch: saved.as_ref().is_some_and(|c| c.watch),
        checked_at: saved.as_ref().and_then(|c| c.checked_at.clone()),
        check_error: saved
            .as_ref()
            .map(|c| c.check_error.clone())
            .unwrap_or_default(),
        base_url: saved.map(|c| c.base_url),
    }
}

async fn saved_connection(state: Owner) -> Result<Option<TandoorConnection>, Error> {
    Ok(state.db(|conn, user| store::connection(conn, user)).await?)
}

async fn status(state: Owner) -> Result<Json<Status>, Error> {
    Ok(Json(status_of(saved_connection(state).await?)))
}

#[derive(Deserialize)]
struct ConnectionInput {
    base_url: String,
    /// Omitted to keep the saved token, e.g. when only the address changes.
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    watch: bool,
}

fn valid_token(token: &str) -> Result<&str, Error> {
    let token = token.trim();
    if token.is_empty() || token.len() > 256 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::InvalidToken);
    }
    Ok(token)
}

/// A cheap authenticated request that every Tandoor version serves.
async fn verify(api: &impl Api) -> Result<(), Error> {
    let page = api.get("api/recipe/?page_size=1").await?;
    if page.is_object() {
        Ok(())
    } else {
        Err(Error::InvalidResponse)
    }
}

async fn connect(state: Owner, Json(input): Json<ConnectionInput>) -> Result<Json<Status>, Error> {
    if !token::available() {
        return Err(Error::Unavailable);
    }
    let base = client::base_url(&input.base_url)?;
    let user = state.user_id.clone();
    let secret = match input.token.as_deref().filter(|t| !t.trim().is_empty()) {
        Some(secret) => valid_token(secret)?.to_owned(),
        None => saved_connection(state.clone())
            .await?
            .and_then(|saved| token::open(&user, &saved.sealed_token))
            .ok_or(Error::InvalidToken)?,
    };
    verify(&Client::new(base.clone(), secret.clone())).await?;
    let sealed = token::seal(&user, &secret).ok_or(Error::Unavailable)?;
    let base_url = base.to_string();
    state
        .clone()
        .db(move |conn, user| store::save_connection(conn, user, &base_url, &sealed, input.watch))
        .await?;
    status(state).await
}

async fn disconnect(state: Owner) -> Result<StatusCode, Error> {
    let found = state
        .db(|conn, user| store::remove_connection(conn, user))
        .await?;
    Ok(crate::request_context::no_content_or_not_found(found)?)
}

pub(crate) fn route() -> Router<AppState> {
    Router::new().route(
        "/api/v1/tandoor/connection",
        get(status).put(connect).delete(disconnect),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use std::sync::Arc;
    use tower::ServiceExt;

    /// Recorded Tandoor responses by request path.
    pub(crate) struct Recorded(pub(crate) Vec<(&'static str, Result<serde_json::Value, Error>)>);

    impl Api for Recorded {
        async fn get(&self, path: &str) -> Result<serde_json::Value, Error> {
            self.0
                .iter()
                .find(|(recorded, _)| *recorded == path)
                .map(|(_, response)| response.clone())
                .unwrap_or(Err(Error::NotFound))
        }
    }

    #[tokio::test]
    async fn verification_needs_an_authorized_json_page() {
        let page = serde_json::json!({"count": 0, "results": []});
        assert!(
            verify(&Recorded(vec![("api/recipe/?page_size=1", Ok(page))]))
                .await
                .is_ok()
        );
        assert_eq!(
            verify(&Recorded(vec![(
                "api/recipe/?page_size=1",
                Err(Error::Unauthorized)
            )]))
            .await,
            Err(Error::Unauthorized)
        );
        assert_eq!(
            verify(&Recorded(vec![(
                "api/recipe/?page_size=1",
                Ok(serde_json::json!([]))
            )]))
            .await,
            Err(Error::InvalidResponse)
        );
    }

    #[test]
    fn tokens_are_single_visible_words() {
        assert_eq!(valid_token(" tda_abc "), Ok("tda_abc"));
        for token in ["", "tda abc", &"x".repeat(257)] {
            assert_eq!(valid_token(token), Err(Error::InvalidToken));
        }
    }

    async fn request(
        router: &axum::Router,
        method: &str,
        body: serde_json::Value,
    ) -> (StatusCode, serde_json::Value) {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri("/api/v1/tandoor/connection")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 10_000).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    #[tokio::test]
    async fn connection_status_never_returns_the_token_and_rejects_bad_input_offline() {
        let (_dir, database, conn) = crate::fixtures::database(&["user"]);
        let sealed = token::seal("user", "tda_secret").unwrap();
        store::save_connection(&conn, "user", "https://recipes.example/", &sealed, true).unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(Owner {
            database: Arc::new(database),
            user_id: "user".into(),
        });
        let (status, body) = request(&router, "GET", serde_json::Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["connected"], true);
        assert_eq!(body["watch"], true);
        assert_eq!(body["base_url"], "https://recipes.example/");
        assert!(!body.to_string().contains("tda_secret"));
        assert!(!body.to_string().contains(&sealed));
        let (status, body) = request(
            &router,
            "PUT",
            serde_json::json!({"base_url": "http://recipes.example", "token": "tda_x"}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "tandoor_invalid_url");
        let (status, body) = request(
            &router,
            "PUT",
            serde_json::json!({"base_url": "https://recipes.example", "token": "bad token"}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "tandoor_invalid_token");
        let (status, _) = request(&router, "DELETE", serde_json::Value::Null).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, body) = request(&router, "GET", serde_json::Value::Null).await;
        assert_eq!(body["connected"], false);
        assert_eq!(body["available"], true);
    }
}
