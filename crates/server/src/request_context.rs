//! Personal-data handlers require the owner extension supplied by authentication.
//! Router state and browser-supplied IDs are never request identity.
use crate::AppState;
use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
};

/// Standard empty response for owner-scoped mutations.
pub(crate) fn no_content_or_not_found(found: bool) -> Result<StatusCode, StatusCode> {
    if found {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

/// The existing UTC fallback remains unchanged until the separate Phase 3
/// date-policy change.
pub(crate) fn utc_today() -> chrono::NaiveDate {
    chrono::Utc::now().date_naive()
}

pub(crate) fn reporting_today(today: Option<String>) -> Result<String, StatusCode> {
    let today = today.unwrap_or_else(|| utc_today().to_string());
    chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d").map_err(|_| StatusCode::BAD_REQUEST)?;
    // Preserve accepted client spelling, including non-padded dates; this is
    // consolidation, not a change to downstream string-based date policies.
    Ok(today)
}

#[derive(Clone)]
pub(crate) struct Owner {
    pub(crate) database: std::sync::Arc<std::path::PathBuf>,
    pub(crate) user_id: std::sync::Arc<str>,
}

impl Owner {
    pub(crate) async fn db<T: Send + 'static>(
        self,
        query: impl FnOnce(
            &mut tracker_db::rusqlite::Connection,
            &str,
        ) -> tracker_db::rusqlite::Result<T>
        + Send
        + 'static,
    ) -> Result<T, StatusCode> {
        let Self { database, user_id } = self;
        crate::with_db(AppState { database }, move |conn| query(conn, &user_id)).await
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Owner {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Owner>()
            .cloned()
            .ok_or(StatusCode::UNAUTHORIZED)
    }
}

/// Synthetic unprotected routers declare their owner explicitly. Authentication
/// tests still use `auth::protect`, which overwrites this extension after verification.
#[cfg(test)]
pub(crate) fn fixture_router(router: axum::Router<AppState>, owner: Owner) -> axum::Router {
    with_fixture_owner(router.with_state(AppState::from(owner.clone())), owner)
}

#[cfg(test)]
pub(crate) fn fixture_app(owner: Owner) -> axum::Router {
    with_fixture_owner(crate::app(AppState::from(owner.clone())), owner)
}

#[cfg(test)]
fn with_fixture_owner(router: axum::Router, owner: Owner) -> axum::Router {
    let fixture = owner;
    router.layer(axum::middleware::from_fn(
        move |mut request: axum::extract::Request, next: axum::middleware::Next| {
            let fixture = fixture.clone();
            async move {
                // Real auth middleware has already supplied the verified owner.
                // Never overwrite it with a synthetic fixture's bootstrap ID.
                if request.extensions().get::<Owner>().is_none() {
                    request.extensions_mut().insert(fixture);
                }
                next.run(request).await
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::Body, http::Request, routing::get};
    use tower::ServiceExt;

    #[test]
    fn found_status_mapping_preserves_empty_success_and_missing_statuses() {
        assert_eq!(no_content_or_not_found(true), Ok(StatusCode::NO_CONTENT));
        assert_eq!(no_content_or_not_found(false), Err(StatusCode::NOT_FOUND));
    }

    #[test]
    fn report_today_preserves_the_existing_date_policy() {
        for value in ["2026-01-02", "2026-1-2", "2026-02-30", "", "invalid"] {
            let expected = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .map(|_| value.to_owned())
                .map_err(|_| StatusCode::BAD_REQUEST);
            assert_eq!(reporting_today(Some(value.into())), expected);
        }
        let before = utc_today().to_string();
        let actual = reporting_today(None).unwrap();
        let after = utc_today().to_string();
        assert!(actual == before || actual == after);
    }

    #[tokio::test]
    async fn fixture_never_overwrites_a_verified_request_owner() {
        let state = Owner {
            database: std::sync::Arc::new("unused.sqlite".into()),
            user_id: "bootstrap".into(),
        };
        let router = Router::new().route(
            "/owner",
            get(|owner: Owner| async move { owner.user_id.to_string() }),
        );
        let mut request = Request::builder()
            .uri("/owner")
            .body(Body::empty())
            .unwrap();
        let mut verified = state.clone();
        verified.user_id = "verified".into();
        request.extensions_mut().insert(verified);
        let response = fixture_router(router, state)
            .oneshot(request)
            .await
            .unwrap();
        let body = axum::body::to_bytes(response.into_body(), 100)
            .await
            .unwrap();
        assert_eq!(body.as_ref(), b"verified");
    }

    #[tokio::test]
    async fn router_state_does_not_authorize_an_owner_request() {
        let state = Owner {
            database: std::sync::Arc::new("unused.sqlite".into()),
            user_id: "bootstrap".into(),
        };
        let router =
            Router::new().route("/owner", get(|_: Owner| async { StatusCode::NO_CONTENT }));
        let rejected = router
            .clone()
            .with_state(AppState::from(state.clone()))
            .oneshot(
                Request::builder()
                    .uri("/owner")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::UNAUTHORIZED);
        let authorized = fixture_router(router, state)
            .oneshot(
                Request::builder()
                    .uri("/owner")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(authorized.status(), StatusCode::NO_CONTENT);
    }
}
