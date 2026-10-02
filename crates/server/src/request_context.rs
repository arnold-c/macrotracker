//! Personal-data handlers must resolve the owner supplied by authentication,
//! never a browser-supplied ID or the bootstrap environment's default owner.
use crate::AppState;
use axum::{
    extract::{FromRef, FromRequestParts},
    http::{StatusCode, request::Parts},
};

pub struct OwnerState<T>(pub T);
impl<S: Send + Sync> FromRequestParts<S> for OwnerState<AppState>
where
    AppState: FromRef<S>,
{
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        if let Some(owner) = parts.extensions.get::<AppState>() {
            return Ok(Self(owner.clone()));
        }
        // Legacy unit fixtures construct unprotected data routers. This
        // fallback does not exist in a deployed build.
        #[cfg(test)]
        {
            Ok(Self(AppState::from_ref(state)))
        }
        #[cfg(not(test))]
        {
            let _ = state;
            Err(StatusCode::UNAUTHORIZED)
        }
    }
}
