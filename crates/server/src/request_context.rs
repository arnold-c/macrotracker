//! Personal-data handlers require the owner extension supplied by authentication.
//! Router state and browser-supplied IDs are never request identity.
use crate::AppState;
use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
};

pub struct OwnerState<T>(pub T);
impl<S: Send + Sync> FromRequestParts<S> for OwnerState<AppState> {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AppState>()
            .cloned()
            .map(Self)
            .ok_or(StatusCode::UNAUTHORIZED)
    }
}

/// Synthetic unprotected routers declare their owner explicitly. Authentication
/// tests still use `auth::protect`, which overwrites this extension after verification.
#[cfg(test)]
pub(crate) fn fixture_router(router: axum::Router<AppState>, owner: AppState) -> axum::Router {
    let fixture = owner.clone();
    router
        .layer(axum::middleware::from_fn(
            move |mut request: axum::extract::Request, next: axum::middleware::Next| {
                let fixture = fixture.clone();
                async move {
                    // Real auth middleware has already supplied the verified owner.
                    // Never overwrite it with a synthetic fixture's bootstrap ID.
                    if request.extensions().get::<AppState>().is_none() {
                        request.extensions_mut().insert(fixture);
                    }
                    next.run(request).await
                }
            },
        ))
        .with_state(owner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::Body, http::Request, routing::get};
    use tower::ServiceExt;

    #[tokio::test]
    async fn fixture_never_overwrites_a_verified_request_owner() {
        let state = AppState {
            database: std::sync::Arc::new("unused.sqlite".into()),
            user_id: "bootstrap".into(),
        };
        let router = Router::new().route(
            "/owner",
            get(|OwnerState(owner): OwnerState<AppState>| async move { owner.user_id.to_string() }),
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
        let state = AppState {
            database: std::sync::Arc::new("unused.sqlite".into()),
            user_id: "bootstrap".into(),
        };
        let router = Router::new().route(
            "/owner",
            get(|OwnerState(_): OwnerState<AppState>| async { StatusCode::NO_CONTENT }),
        );
        let rejected = router
            .clone()
            .with_state(state.clone())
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
