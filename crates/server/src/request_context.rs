//! Personal-data handlers require the owner extension supplied by authentication.
//! Router state and browser-supplied IDs are never request identity.
use crate::AppState;
use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tracker_db::rusqlite::Connection;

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

/// A validated request date retains the caller's spelling for compatibility.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct LocalDate {
    text: String,
    day: chrono::NaiveDate,
}

impl TryFrom<String> for LocalDate {
    type Error = chrono::ParseError;
    fn try_from(text: String) -> Result<Self, Self::Error> {
        let day = chrono::NaiveDate::parse_from_str(&text, "%Y-%m-%d")?;
        Ok(Self { text, day })
    }
}

impl LocalDate {
    pub(crate) fn day(&self) -> chrono::NaiveDate {
        self.day
    }
}

impl std::ops::Deref for LocalDate {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl std::fmt::Display for LocalDate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.text)
    }
}

pub(crate) fn reporting_today(today: Option<LocalDate>) -> String {
    today
        .map(|date| date.to_string())
        .unwrap_or_else(|| utc_today().to_string())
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
        with_db(AppState { database }, move |conn| query(conn, &user_id)).await
    }

    /// Like `db`, for read-only queries whose result is useless once the
    /// client has gone: dropping the request, as when a browser aborts a
    /// superseded search, interrupts the running SQLite statement.
    pub(crate) async fn interruptible_db<T: Send + 'static>(
        self,
        query: impl FnOnce(
            &mut tracker_db::rusqlite::Connection,
            &str,
        ) -> tracker_db::rusqlite::Result<T>
        + Send
        + 'static,
    ) -> Result<T, StatusCode> {
        let request = CancelOnDrop::default();
        let cancelled = request.0.clone();
        self.db(move |conn, user_id| {
            conn.progress_handler(
                CANCEL_CHECK_STEPS,
                Some(move || cancelled.load(Ordering::Relaxed)),
            );
            query(conn, user_id)
        })
        .await
    }
}

/// SQLite virtual-machine steps between cancellation checks.
const CANCEL_CHECK_STEPS: std::ffi::c_int = 1_000;

/// Flags cancellation when dropped, including when a request future is
/// dropped before its blocking query finishes. A flag, unlike
/// `sqlite3_interrupt`, also stops a statement that has not started yet.
#[derive(Default)]
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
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
    with_fixture_owner(
        crate::application::app(AppState::from(owner.clone())),
        owner,
    )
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

// Open one connection per blocking request; SQLite WAL allows concurrent
// readers while imports write. No connection crosses an async suspension.
pub(crate) async fn with_db<T: Send + 'static>(
    state: impl Into<AppState> + Send + 'static,
    query: impl FnOnce(&mut Connection) -> tracker_db::rusqlite::Result<T> + Send + 'static,
) -> Result<T, StatusCode> {
    let state = state.into();
    tokio::task::spawn_blocking(move || {
        let mut conn = tracker_db::open_existing(&state.database)?;
        query(&mut conn)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|err| match err {
        tracker_db::rusqlite::Error::QueryReturnedNoRows
        | tracker_db::rusqlite::Error::InvalidParameterName(_) => StatusCode::BAD_REQUEST,
        tracker_db::rusqlite::Error::SqliteFailure(ref failure, _)
            if failure.code == tracker_db::rusqlite::ErrorCode::ConstraintViolation =>
        {
            StatusCode::BAD_REQUEST
        }
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    })
}

pub(crate) fn valid_local_day(timestamp: &str, local_date: &str, zone: &str) -> bool {
    let Ok(instant) = chrono::DateTime::parse_from_rfc3339(timestamp) else {
        return false;
    };
    let Ok(day) = LocalDate::try_from(local_date.to_owned()) else {
        return false;
    };
    let Ok(zone) = zone.parse::<chrono_tz::Tz>() else {
        return false;
    };
    instant.with_timezone(&zone).date_naive() == day.day()
}

#[derive(serde::Serialize)]
pub(crate) struct CreatedEntry {
    pub(crate) id: String,
}

#[cfg(test)]
mod tests {
    use super::{
        LocalDate, Owner, fixture_app, fixture_router, no_content_or_not_found, reporting_today,
        utc_today, valid_local_day,
    };
    use crate::AppState;
    use axum::{
        Router,
        body::Body,
        http::{Request, StatusCode},
        routing::get,
    };
    use tower::ServiceExt;

    #[tokio::test]
    async fn dropping_an_interruptible_query_stops_sqlite() {
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("tracker.sqlite");
        drop(tracker_db::open(&database).unwrap());
        let owner = Owner {
            database: database.into(),
            user_id: "owner".into(),
        };
        let (started, running) = tokio::sync::oneshot::channel();
        let (finished, outcome) = tokio::sync::oneshot::channel();
        let request = tokio::spawn(owner.interruptible_db(move |conn, _| {
            started.send(()).unwrap();
            let endless = conn.query_row(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n)
                 SELECT count(*) FROM n",
                [],
                |row| row.get::<_, i64>(0),
            );
            finished.send(endless.is_err()).unwrap();
            endless
        }));
        running.await.unwrap();
        request.abort();
        let interrupted = tokio::time::timeout(std::time::Duration::from_secs(10), outcome)
            .await
            .expect("the dropped request stops its query")
            .unwrap();
        assert!(interrupted);
    }

    #[test]
    fn found_status_mapping_preserves_empty_success_and_missing_statuses() {
        assert_eq!(no_content_or_not_found(true), Ok(StatusCode::NO_CONTENT));
        assert_eq!(no_content_or_not_found(false), Err(StatusCode::NOT_FOUND));
    }

    #[tokio::test]
    async fn invalid_validated_dates_remain_400_and_do_not_write() {
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('date-owner')", [])
            .unwrap();
        drop(conn);
        let router = fixture_app(Owner {
            database: database.into(),
            user_id: "date-owner".into(),
        });
        for uri in [
            "/api/v1/weight-trend?date=invalid",
            "/api/v1/weight-trend?today=invalid",
            "/api/v1/targets/2026-01-01?today=invalid",
            "/api/v1/expenditure?date=2026-01-01&today=invalid",
            "/api/v1/programs?date=2026-02-30",
            "/api/v1/targets/invalid",
            "/api/v1/diary/balance?from=invalid&to=2026-01-02",
        ] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{uri}");
        }
        let response = router
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/logged-days/invalid")
                    .header("content-type", "application/json")
                    .body(Body::from("{\"complete\":true}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let conn = tracker_db::open_existing(&directory.path().join("tracker.sqlite")).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM logged_days", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn evidence_boundary_tracks_explicit_today_not_server_midnight() {
        let conn = tracker_db::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('owner');
            INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');
            INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
            VALUES ('entry','owner','food',1,100,'2026-01-02T12:00:00Z','2026-01-02','Pacific/Auckland');
            INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',2000);").unwrap();
        // Ahead of UTC: yesterday on the phone is still today on the server.
        let utc =
            tracker_db::summary::for_day_at(&conn, "owner", "2026-01-02", "2026-01-02").unwrap();
        let phone =
            tracker_db::summary::for_day_at(&conn, "owner", "2026-01-02", "2026-01-03").unwrap();
        assert!(!utc.logged);
        assert!(phone.logged);
        assert_eq!(utc.nutrients, phone.nutrients);
        // Behind UTC: today's phone intake must not become model evidence.
        assert!(
            !tracker_db::summary::for_day_at(&conn, "owner", "2026-01-02", "2026-01-02")
                .unwrap()
                .logged
        );
        assert!(
            tracker_db::summary::for_day_at(&conn, "owner", "2026-01-02", "2026-01-03")
                .unwrap()
                .logged
        );
    }

    #[test]
    fn local_dates_preserve_validation_and_client_spelling() {
        for value in ["2026-01-02", "2026-1-2", "2026-02-30", "", "invalid"] {
            let expected = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d");
            let actual = serde_json::from_value::<LocalDate>(serde_json::json!(value));
            assert_eq!(actual.is_ok(), expected.is_ok());
            if let Ok(date) = actual {
                assert_eq!(date.day(), expected.unwrap());
                assert_eq!(date.to_string(), value);
                assert_eq!(reporting_today(Some(date)), value);
            }
        }
        let before = utc_today().to_string();
        let actual = reporting_today(None);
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
    #[test]
    fn local_day_handles_midnight_and_daylight_saving() {
        assert!(valid_local_day(
            "2026-01-01T04:30:00Z",
            "2025-12-31",
            "America/Toronto"
        ));
        assert!(valid_local_day(
            "2026-07-01T03:30:00Z",
            "2026-06-30",
            "America/Toronto"
        ));
        assert!(!valid_local_day(
            "2026-07-01T03:30:00Z",
            "2026-07-01",
            "America/Toronto"
        ));
        assert!(!valid_local_day(
            "2026-01-01T04:30:00Z",
            "2025-12-31",
            "bogus"
        ));
    }
}
