//! Personal profile and preference transport; updates retain atomic scope.
use crate::request_context::LocalDate;
use crate::{AppState, Owner};
use axum::{Json, Router, http::StatusCode, routing::get};
use serde::{Deserialize, Serialize};

async fn get_profile(state: Owner) -> Result<Json<tracker_db::profile::Profile>, StatusCode> {
    let profile = state
        .db(move |conn, user_id| tracker_db::profile::get(conn, user_id))
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(profile))
}

async fn put_profile(
    state: Owner,
    Json(profile): Json<tracker_db::profile::Profile>,
) -> Result<StatusCode, StatusCode> {
    if LocalDate::try_from(profile.birth_date.clone()).is_err() {
        return Err(StatusCode::BAD_REQUEST);
    }
    state
        .db(move |conn, user_id| tracker_db::profile::save(conn, user_id, &profile))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, Deserialize)]
struct PreferencesPayload {
    #[serde(default)]
    weight_unit: Option<String>,
    #[serde(default)]
    week_start: Option<String>,
    #[serde(default)]
    diary_show_all_hours: Option<bool>,
    #[serde(default)]
    diary_show_all_hours_mobile: Option<bool>,
    #[serde(default)]
    diary_start_hour: Option<u8>,
    #[serde(default)]
    diary_end_hour: Option<u8>,
    /// The web app's colour schemes, shared across the user's devices. The
    /// server only checks that it is a bounded JSON object.
    #[serde(default)]
    colour_schemes: Option<serde_json::Value>,
}

async fn get_preferences(state: Owner) -> Result<Json<PreferencesPayload>, StatusCode> {
    let (unit, week_start, diary_show_all_hours, mobile, (start_hour, end_hour), schemes) = state
        .db(move |conn, user_id| {
            Ok((
                tracker_db::preferences::weight_unit(conn, user_id)?,
                tracker_db::preferences::week_start(conn, user_id)?,
                tracker_db::preferences::diary_show_all_hours(conn, user_id)?,
                tracker_db::preferences::diary_show_all_hours_mobile(conn, user_id)?,
                tracker_db::preferences::diary_hour_range(conn, user_id)?,
                tracker_db::preferences::colour_schemes(conn, user_id)?,
            ))
        })
        .await?;
    Ok(Json(PreferencesPayload {
        weight_unit: Some(
            match unit {
                tracker_core::units::WeightUnit::Kilogram => "kg",
                tracker_core::units::WeightUnit::Pound => "lb",
            }
            .into(),
        ),
        week_start: Some(week_start),
        diary_show_all_hours: Some(diary_show_all_hours),
        diary_show_all_hours_mobile: Some(mobile),
        diary_start_hour: Some(start_hour),
        diary_end_hour: Some(end_hour),
        colour_schemes: schemes.and_then(|text| serde_json::from_str(&text).ok()),
    }))
}

async fn put_preferences(
    state: Owner,
    Json(payload): Json<PreferencesPayload>,
) -> Result<StatusCode, StatusCode> {
    let unit = match payload.weight_unit.as_deref() {
        Some("kg") => Some(tracker_core::units::WeightUnit::Kilogram),
        Some("lb") => Some(tracker_core::units::WeightUnit::Pound),
        None => None,
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    if payload.diary_start_hour.is_some_and(|hour| hour > 23)
        || payload.diary_end_hour.is_some_and(|hour| hour > 23)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    if payload
        .week_start
        .as_deref()
        .is_some_and(|start| !matches!(start, "monday" | "sunday"))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let colour_schemes = match &payload.colour_schemes {
        None => None,
        Some(value @ serde_json::Value::Object(_)) => {
            let text = value.to_string();
            if text.len() > tracker_db::preferences::MAX_COLOUR_SCHEMES_BYTES {
                return Err(StatusCode::PAYLOAD_TOO_LARGE);
            }
            Some(text)
        }
        Some(_) => return Err(StatusCode::BAD_REQUEST),
    };
    state
        .db(move |conn, user_id| {
            let tx = conn.transaction()?;
            if let Some(unit) = unit {
                tracker_db::preferences::set_weight_unit(&tx, user_id, unit)?;
            }
            if let Some(start) = payload.week_start {
                tracker_db::preferences::set_week_start(&tx, user_id, &start)?;
            }
            if let Some(show) = payload.diary_show_all_hours {
                tracker_db::preferences::set_diary_show_all_hours(&tx, user_id, show)?;
            }
            if let Some(show) = payload.diary_show_all_hours_mobile {
                tracker_db::preferences::set_diary_show_all_hours_mobile(&tx, user_id, show)?;
            }
            if payload.diary_start_hour.is_some() || payload.diary_end_hour.is_some() {
                let (start, end) = tracker_db::preferences::diary_hour_range(&tx, user_id)?;
                tracker_db::preferences::set_diary_hour_range(
                    &tx,
                    user_id,
                    payload.diary_start_hour.unwrap_or(start),
                    payload.diary_end_hour.unwrap_or(end),
                )?;
            }
            if let Some(text) = colour_schemes {
                tracker_db::preferences::set_colour_schemes(&tx, user_id, &text)?;
            }
            tx.commit()
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/profile", get(get_profile).put(put_profile))
        .route(
            "/api/v1/preferences",
            get(get_preferences).put(put_preferences),
        )
}
#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use std::sync::Arc;
    use tower::ServiceExt;
    #[tokio::test]
    async fn weight_unit_preference_round_trip() {
        let (_dir, database, conn) = crate::fixtures::database(&["test-user"]);
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/preferences")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let initial: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(initial["weight_unit"], "kg");
        assert_eq!(initial["diary_show_all_hours"], false);
        assert_eq!(initial["diary_start_hour"], 0);
        assert_eq!(initial["diary_end_hour"], 23);
        let response = router.clone().oneshot(
            Request::builder().method("PUT").uri("/api/v1/preferences")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"weight_unit":"kg","diary_show_all_hours":true,"diary_start_hour":7,"diary_end_hour":0}"#)).unwrap()
        ).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/preferences")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"weight_unit":"lb"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/preferences")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["weight_unit"], "lb");
        assert_eq!(saved["diary_show_all_hours"], true);
        assert_eq!(saved["diary_start_hour"], 7);
        assert_eq!(saved["diary_end_hour"], 0);
    }
    #[tokio::test]
    async fn visibility_only_patch_preserves_other_preferences_and_owner_scope() {
        let (_dir, database, conn) = crate::fixtures::database(&["one", "two"]);
        tracker_db::preferences::set_weight_unit(
            &conn,
            "one",
            tracker_core::units::WeightUnit::Pound,
        )
        .unwrap();
        tracker_db::preferences::set_week_start(&conn, "one", "sunday").unwrap();
        tracker_db::preferences::set_diary_hour_range(&conn, "one", 7, 0).unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database.clone()),
            user_id: "one".into(),
        });
        for (body, expected) in [
            (r#"{"diary_show_all_hours":true}"#, StatusCode::NO_CONTENT),
            (
                r#"{"weight_unit":"stone","diary_show_all_hours":false}"#,
                StatusCode::BAD_REQUEST,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method("PUT")
                        .uri("/api/v1/preferences")
                        .header("content-type", "application/json")
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
        }
        let conn = tracker_db::open_existing(&database).unwrap();
        assert!(tracker_db::preferences::diary_show_all_hours(&conn, "one").unwrap());
        assert!(!tracker_db::preferences::diary_show_all_hours(&conn, "two").unwrap());
        assert_eq!(
            tracker_db::preferences::weight_unit(&conn, "one").unwrap(),
            tracker_core::units::WeightUnit::Pound
        );
        assert_eq!(
            tracker_db::preferences::week_start(&conn, "one").unwrap(),
            "sunday"
        );
        assert_eq!(
            tracker_db::preferences::diary_hour_range(&conn, "one").unwrap(),
            (7, 0)
        );
    }
    #[tokio::test]
    async fn diary_hour_range_validates_and_updates_individual_endpoints() {
        let (_dir, database, conn) = crate::fixtures::database(&["test-user"]);
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        for (payload, status) in [
            (
                r#"{"weight_unit":"kg","diary_start_hour":7}"#,
                StatusCode::NO_CONTENT,
            ),
            (
                r#"{"weight_unit":"kg","diary_end_hour":0}"#,
                StatusCode::NO_CONTENT,
            ),
            (
                r#"{"weight_unit":"lb","diary_start_hour":24}"#,
                StatusCode::BAD_REQUEST,
            ),
            (
                r#"{"weight_unit":"lb","diary_end_hour":24}"#,
                StatusCode::BAD_REQUEST,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method("PUT")
                        .uri("/api/v1/preferences")
                        .header("content-type", "application/json")
                        .body(Body::from(payload))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status);
        }
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/preferences")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["diary_start_hour"], 7);
        assert_eq!(saved["diary_end_hour"], 0);
        assert_eq!(saved["weight_unit"], "kg");
    }
    #[tokio::test]
    async fn colour_schemes_round_trip_and_reject_non_objects() {
        let (_dir, database, conn) = crate::fixtures::database(&["test-user"]);
        tracker_db::preferences::set_week_start(&conn, "test-user", "sunday").unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let put = |body: String| {
            Request::builder()
                .method("PUT")
                .uri("/api/v1/preferences")
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap()
        };
        let get = || {
            Request::builder()
                .uri("/api/v1/preferences")
                .body(Body::empty())
                .unwrap()
        };
        let read = |response: axum::response::Response| async {
            serde_json::from_slice::<serde_json::Value>(
                &to_bytes(response.into_body(), 100_000).await.unwrap(),
            )
            .unwrap()
        };
        let initial = read(router.clone().oneshot(get()).await.unwrap()).await;
        assert!(initial["colour_schemes"].is_null());
        let schemes = serde_json::json!({
            "custom": [{"id": "a", "name": "Mine", "base": "dark",
                        "colours": {"accent": "#123456"}}],
            "selected": {"light": "default-light", "dark": "a"},
        });
        let body = serde_json::json!({ "colour_schemes": schemes }).to_string();
        let response = router.clone().oneshot(put(body)).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        for (body, status) in [
            (
                r#"{"colour_schemes":[1,2]}"#.to_string(),
                StatusCode::BAD_REQUEST,
            ),
            (
                r#"{"colour_schemes":"text"}"#.to_string(),
                StatusCode::BAD_REQUEST,
            ),
            (
                serde_json::json!({ "colour_schemes": {
                    "x": "a".repeat(tracker_db::preferences::MAX_COLOUR_SCHEMES_BYTES)
                }})
                .to_string(),
                StatusCode::PAYLOAD_TOO_LARGE,
            ),
        ] {
            let response = router.clone().oneshot(put(body)).await.unwrap();
            assert_eq!(response.status(), status);
        }
        let saved = read(router.oneshot(get()).await.unwrap()).await;
        assert_eq!(saved["colour_schemes"], schemes);
        assert_eq!(saved["week_start"], "sunday");
    }
    #[tokio::test]
    async fn profile_can_be_revised() {
        let (_dir, database, conn) = crate::fixtures::database(&["test-user"]);
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/profile")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let payload = serde_json::json!({"formula_sex":"female", "birth_date":"1990-01-01",
            "height_cm":165.0, "activity_factor":1.3});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/profile")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/profile")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["height_cm"], 165.0);
    }
}
