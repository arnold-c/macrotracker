//! Diary transport, completeness mutations and diary report registration.
use crate::reporting::{
    self, BalanceParams, DailySummary, DailyTotal, DayBalance, ReportParams, TodaySummary,
};
use crate::request_context::{
    CreatedEntry, LocalDate, no_content_or_not_found, reporting_today, valid_local_day,
};
use crate::{AppState, Owner, diary_recipes, macro_reports};
use axum::{
    Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    routing::get,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct NewDiaryEntry {
    food_id: String,
    portion_id: String,
    quantity: f64,
    eaten_at: String,
    local_date: String,
    time_zone: String,
}

#[derive(Deserialize)]
struct DiaryParams {
    date: String,
    #[serde(default, rename = "today")]
    _today: Option<String>,
}

async fn add_diary_entry(
    state: Owner,
    Json(entry): Json<NewDiaryEntry>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    if !entry.quantity.is_finite()
        || entry.quantity <= 0.0
        || !valid_local_day(&entry.eaten_at, &entry.local_date, &entry.time_zone)
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let id = state
        .db(move |conn, user_id| {
            tracker_db::diary::add_entry(
                conn,
                &tracker_db::diary::NewEntry {
                    user_id: user_id,
                    food_id: &entry.food_id,
                    portion_id: &entry.portion_id,
                    quantity: entry.quantity,
                    eaten_at: &entry.eaten_at,
                    local_date: &entry.local_date,
                    time_zone: &entry.time_zone,
                },
            )
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id })))
}

async fn diary_for_day(
    state: Owner,
    Query(params): Query<DiaryParams>,
) -> Result<Json<Vec<tracker_db::diary::Entry>>, StatusCode> {
    let entries = state
        .db(move |conn, user_id| tracker_db::diary::entries_for_day(conn, user_id, &params.date))
        .await?;
    Ok(Json(entries))
}

async fn diary_dates(state: Owner) -> Result<Json<Vec<String>>, StatusCode> {
    Ok(Json(
        state
            .db(move |conn, user_id| tracker_db::diary::dates(conn, user_id, None))
            .await?,
    ))
}

/// Intake against the calorie target for each logged day in `from..=to`.
async fn diary_balance(
    state: Owner,
    Query(params): Query<BalanceParams>,
) -> Result<Json<Vec<DayBalance>>, StatusCode> {
    reporting::diary_balance(state, params).await
}

#[derive(Deserialize)]
struct DiaryAmount {
    portion_id: String,
    quantity: f64,
    food_id: Option<String>,
}

async fn update_diary_amount(
    state: Owner,
    Path(id): Path<String>,
    Json(amount): Json<DiaryAmount>,
) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| {
                if let Some(food_id) = amount.food_id {
                    tracker_db::diary::replace_food(
                        conn,
                        user_id,
                        &id,
                        &food_id,
                        &amount.portion_id,
                        amount.quantity,
                    )
                } else {
                    tracker_db::diary::update_amount(
                        conn,
                        user_id,
                        &id,
                        &amount.portion_id,
                        amount.quantity,
                    )
                }
            })
            .await?,
    )
}

#[derive(Deserialize)]
struct DiaryTransfer {
    ids: Vec<String>,
    eaten_at: String,
    eaten_ats: Option<Vec<String>>,
    local_date: String,
    time_zone: String,
    copy: bool,
}

async fn transfer_diary_entries(
    state: Owner,
    Json(transfer): Json<DiaryTransfer>,
) -> Result<StatusCode, StatusCode> {
    let eaten_ats = transfer
        .eaten_ats
        .unwrap_or_else(|| vec![transfer.eaten_at; transfer.ids.len()]);
    if transfer.ids.is_empty()
        || transfer.ids.len() > 500
        || eaten_ats.len() != transfer.ids.len()
        || !eaten_ats
            .iter()
            .all(|when| valid_local_day(when, &transfer.local_date, &transfer.time_zone))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    no_content_or_not_found(
        state
            .db(move |conn, user_id| {
                tracker_db::diary::transfer_entries_at(
                    conn,
                    user_id,
                    &transfer.ids,
                    &eaten_ats,
                    &transfer.local_date,
                    &transfer.time_zone,
                    transfer.copy,
                )
            })
            .await?,
    )
}

async fn delete_diary_entry(
    state: Owner,
    Path(id): Path<String>,
) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user_id| tracker_db::diary::delete_entry(conn, user_id, &id))
            .await?,
    )
}

async fn day_summary(
    state: Owner,
    Path(date): Path<String>,
) -> Result<Json<DailySummary>, StatusCode> {
    let summary = state
        .db(move |conn, user_id| {
            tracker_db::summary::for_day_at(conn, user_id, &date, &reporting_today(None))
        })
        .await?;
    Ok(Json(DailySummary {
        entry_count: summary.entry_count,
        logged: summary.logged,
        incomplete: summary.incomplete,
        nutrients: summary
            .nutrients
            .into_iter()
            .map(|(key, amount)| DailyTotal { key, amount })
            .collect(),
    }))
}

/// The phone supplies its local date; the server never guesses its zone.
async fn today_summary(
    state: Owner,
    Query(params): Query<ReportParams>,
) -> Result<Json<TodaySummary>, StatusCode> {
    reporting::today_summary(state, params).await
}

#[derive(Deserialize)]
struct Completeness {
    complete: bool,
}

async fn clear_day(state: Owner, Path(date): Path<LocalDate>) -> Result<StatusCode, StatusCode> {
    state
        .db(move |conn, user_id| tracker_db::summary::clear_override(conn, user_id, &date))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mark_day(
    state: Owner,
    Path(date): Path<LocalDate>,
    Json(body): Json<Completeness>,
) -> Result<StatusCode, StatusCode> {
    state
        .db(move |conn, user_id| {
            tracker_db::summary::set_complete(conn, user_id, &date, body.complete)
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/diary", get(diary_for_day).post(add_diary_entry))
        .route(
            "/api/v1/diary/transfer",
            axum::routing::post(transfer_diary_entries),
        )
        .route(
            "/api/v1/diary/{id}/recipe",
            get(diary_recipes::get).put(diary_recipes::save),
        )
        .route(
            "/api/v1/diary/{id}",
            axum::routing::delete(delete_diary_entry).patch(update_diary_amount),
        )
        .route("/api/v1/summary/{date}", get(day_summary))
        .route("/api/v1/summary/today", get(today_summary))
        .route(
            "/api/v1/logged-days/{date}",
            axum::routing::put(mark_day).delete(clear_day),
        )
        .route("/api/v1/diary/dates", get(diary_dates))
        .route("/api/v1/diary/balance", get(diary_balance))
        .route("/api/v1/diary/macros", get(macro_reports::series))
}
#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use std::sync::Arc;
    use tower::ServiceExt;
    use tracker_core::food::FoodSource;
    use tracker_db::foods;
    #[tokio::test]
    async fn legacy_read_date_lookups_accept_unknown_date_strings_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: database.into(),
            user_id: "test-user".into(),
        });
        for uri in [
            "/api/v1/diary?date=invalid&today=invalid",
            "/api/v1/summary/invalid",
        ] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
        let conn = tracker_db::open_existing(&dir.path().join("tracker.sqlite")).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM log_entries", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    #[tokio::test]
    async fn diary_balance_reports_daily_intake_and_rejects_bad_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        let id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Cnf,
                source_id: Some("plain".into()),
                name: "Plain food".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 100.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let entry = serde_json::json!({"food_id":id,"portion_id":"100g","quantity":1.25,
            "eaten_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
        let created = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/diary")
                    .header("content-type", "application/json")
                    .body(Body::from(entry.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::CREATED);
        let get = |uri: &'static str| {
            let router = router.clone();
            async move {
                router
                    .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                    .await
                    .unwrap()
            }
        };
        let ok = get("/api/v1/diary/balance?from=2026-01-01&to=2026-01-31&today=2026-02-01").await;
        assert_eq!(ok.status(), StatusCode::OK);
        let days: serde_json::Value =
            serde_json::from_slice(&to_bytes(ok.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(days[0]["date"], "2026-01-01");
        assert_eq!(days[0]["intake_kcal"], 125.0);
        assert!(days[0]["target_kcal"].is_null());
        assert_eq!(days.as_array().unwrap().len(), 1);
        assert_eq!(
            get("/api/v1/diary/balance?from=2026-02-01&to=2026-01-01")
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            get("/api/v1/diary/balance?from=2026-01-01&to=2026-12-31")
                .await
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
    #[tokio::test]
    async fn widget_summary_uses_phone_date() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        tracker_db::weigh_ins::add(
            &conn,
            &tracker_db::weigh_ins::NewWeighIn {
                user_id: "test-user",
                measured_at: "2026-01-01T12:00:00Z",
                local_date: "2026-01-01",
                time_zone: "UTC",
                kg: 80.0,
            },
        )
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/summary/today?date=2026-01-02")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(body["date"], "2026-01-02");
        assert_eq!(body["trend_kg"], 80.0);
        assert_eq!(body["diary"]["logged"], false);
        assert!(body["target"].is_null());
    }
    #[tokio::test]
    async fn daily_summary_respects_incomplete_markers() {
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
        let uri = "/api/v1/summary/2026-01-01";
        let response = router
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(body["logged"], false);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/logged-days/2026-01-01")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"complete":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(body["logged"], false);
        assert_eq!(body["entry_count"], 0);
    }
}
