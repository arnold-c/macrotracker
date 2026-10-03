//! Owner-scoped weigh-in transport and recorded-day validation.
use crate::request_context::{CreatedEntry, no_content_or_not_found, valid_local_day};
use crate::{AppState, Owner};
use axum::{Json, Router, extract::Path, http::StatusCode, routing::get};
use serde::Deserialize;

#[derive(Deserialize)]
struct NewWeight {
    measured_at: String,
    local_date: String,
    time_zone: String,
    kg: f64,
}

impl NewWeight {
    fn validate(&self) -> Result<(), StatusCode> {
        if !self.kg.is_finite()
            || self.kg <= 0.0
            || !valid_local_day(&self.measured_at, &self.local_date, &self.time_zone)
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(())
    }
}

async fn add_weight(
    state: Owner,
    Json(weight): Json<NewWeight>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    weight.validate()?;
    let id = state
        .db(move |conn, user_id| {
            tracker_db::weigh_ins::add(
                conn,
                &tracker_db::weigh_ins::NewWeighIn {
                    user_id: user_id,
                    measured_at: &weight.measured_at,
                    local_date: &weight.local_date,
                    time_zone: &weight.time_zone,
                    kg: weight.kg,
                },
            )
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id })))
}

async fn list_weights(
    state: Owner,
) -> Result<Json<Vec<tracker_db::weigh_ins::WeighIn>>, StatusCode> {
    let weights = state
        .db(move |conn, user_id| tracker_db::weigh_ins::list(conn, user_id))
        .await?;
    Ok(Json(weights))
}

async fn update_weight(
    state: Owner,
    Path(id): Path<String>,
    Json(weight): Json<NewWeight>,
) -> Result<StatusCode, StatusCode> {
    weight.validate()?;
    no_content_or_not_found(
        state
            .db(move |conn, user_id| {
                tracker_db::weigh_ins::update(
                    conn,
                    &id,
                    &tracker_db::weigh_ins::NewWeighIn {
                        user_id: user_id,
                        measured_at: &weight.measured_at,
                        local_date: &weight.local_date,
                        time_zone: &weight.time_zone,
                        kg: weight.kg,
                    },
                )
            })
            .await?,
    )
}

async fn delete_weight(state: Owner, Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| tracker_db::weigh_ins::delete(conn, user_id, &id))
            .await?,
    )
}

pub(crate) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/weigh-ins", get(list_weights).post(add_weight))
        .route(
            "/api/v1/weigh-ins/{id}",
            axum::routing::delete(delete_weight).put(update_weight),
        )
}

#[cfg(test)]
mod tests {
    use super::NewWeight;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use std::sync::Arc;
    use tower::ServiceExt;
    #[test]
    fn weight_validation_requires_positive_mass_and_consistent_recorded_day() {
        let mut weight = NewWeight {
            measured_at: "2026-01-01T04:30:00Z".into(),
            local_date: "2025-12-31".into(),
            time_zone: "America/Toronto".into(),
            kg: 80.0,
        };
        assert!(weight.validate().is_ok());
        for kg in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            weight.kg = kg;
            assert_eq!(weight.validate(), Err(StatusCode::BAD_REQUEST));
        }
        weight.kg = 80.0;
        weight.local_date = "2026-01-01".into();
        assert_eq!(weight.validate(), Err(StatusCode::BAD_REQUEST));
        weight.time_zone = "UTC".into();
        assert!(weight.validate().is_ok());
        weight.time_zone = "invalid".into();
        assert_eq!(weight.validate(), Err(StatusCode::BAD_REQUEST));
        weight.time_zone = "UTC".into();
        weight.measured_at = "invalid".into();
        assert_eq!(weight.validate(), Err(StatusCode::BAD_REQUEST));
    }
    #[tokio::test]
    async fn weigh_in_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let payload = serde_json::json!({"measured_at":"2026-01-01T04:30:00Z",
            "local_date":"2025-12-31", "time_zone":"America/Toronto", "kg":80.2});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/weigh-ins")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let created: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        let entry_id = created["id"].as_str().unwrap();
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/weigh-ins")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let listed: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(listed[0]["local_date"], "2025-12-31");
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/weight-trend")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let trend: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(trend[0]["date"], "2025-12-31");
        assert_eq!(trend[0]["kg"], 80.2);
        let response = router
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/api/v1/weigh-ins/{entry_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }
}
