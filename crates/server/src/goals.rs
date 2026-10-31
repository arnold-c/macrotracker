//! Program configuration, target projections and weekly confirmation routes.
use crate::reporting::{self, TargetPayload, formula_prior_for};
use crate::request_context::{CreatedEntry, LocalDate, reporting_today, utc_today};
use crate::{AppState, Owner, check_ins};
use axum::{
    Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    routing::get,
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct TodayParams {
    today: Option<LocalDate>,
}

#[derive(Deserialize)]
struct PriorParams {
    date: LocalDate,
    #[serde(default, rename = "today")]
    _today: Option<String>,
}

#[derive(Deserialize)]
struct NewGoal {
    rate_kg_week: Option<f64>,
    rate_percent_week: Option<f64>,
    protein_g_kg: f64,
    fat_g_kg: f64,
    started_on: String,
    prior_mean: f64,
    prior_sd: f64,
    target_weight_kg: Option<f64>,
}

#[derive(Serialize)]
struct GoalPayload {
    id: String,
    rate_kg_week: Option<f64>,
    rate_percent_week: Option<f64>,
    protein_g_kg: f64,
    fat_g_kg: f64,
    started_on: Option<String>,
    prior_mean: Option<f64>,
    prior_sd: Option<f64>,
    target_weight_kg: Option<f64>,
}

async fn get_goal(state: Owner) -> Result<Json<GoalPayload>, StatusCode> {
    let goal = state
        .db(move |conn, user_id| tracker_db::goals::current(conn, user_id))
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(GoalPayload {
        id: goal.id,
        rate_kg_week: goal
            .rate_percent_week
            .is_none()
            .then_some(goal.rate_kg_week),
        rate_percent_week: goal.rate_percent_week,
        protein_g_kg: goal.protein_g_kg,
        fat_g_kg: goal.fat_g_kg,
        started_on: goal.started_on,
        prior_mean: goal.prior_mean,
        prior_sd: goal.prior_sd,
        target_weight_kg: goal.target_weight_kg,
    }))
}

/// Validate confirmed-start metadata; configuration validation stays in db.
/// Defer the clock exactly as before, after prior/date/reference validation.
fn confirmed_program_prior(
    goal: &NewGoal,
    today: impl FnOnce() -> chrono::NaiveDate,
) -> Result<tracker_core::expenditure::Prior, StatusCode> {
    let prior = tracker_core::expenditure::Prior::new(goal.prior_mean, goal.prior_sd)
        .ok_or(StatusCode::BAD_REQUEST)?;
    let start = LocalDate::try_from(goal.started_on.clone())
        .map_err(|_| StatusCode::BAD_REQUEST)?
        .day();
    if goal
        .target_weight_kg
        .is_some_and(|kg| !kg.is_finite() || kg <= 0.0)
        || start > today()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok(prior)
}

async fn set_goal(
    state: Owner,
    Json(goal): Json<NewGoal>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    let prior = confirmed_program_prior(&goal, utc_today)?;
    let id = state
        .db(move |conn, user_id| {
            tracker_db::goals::start_program(
                conn,
                &tracker_db::goals::ProgramInput {
                    start: tracker_db::goals::ProgramStart::Confirmed {
                        started_on: &goal.started_on,
                        prior: prior,
                        target_weight_kg: goal.target_weight_kg,
                    },
                    ..tracker_db::goals::ProgramInput::configuration(
                        user_id,
                        goal.rate_kg_week,
                        goal.rate_percent_week,
                        goal.protein_g_kg,
                        goal.fat_g_kg,
                    )
                },
            )
        })
        .await?;
    Ok((StatusCode::CREATED, Json(CreatedEntry { id })))
}

#[derive(Serialize)]
struct PriorPayload {
    mean: f64,
    sd: f64,
    lower80: f64,
    upper80: f64,
}

async fn preview_prior(
    state: Owner,
    Query(params): Query<PriorParams>,
) -> Result<Json<PriorPayload>, StatusCode> {
    let date = params.date.day();
    let prior = state
        .db(move |conn, user_id| formula_prior_for(conn, user_id, date))
        .await?;
    let (lower80, upper80) = prior.interval80();
    Ok(Json(PriorPayload {
        mean: prior.mean,
        sd: prior.sd,
        lower80,
        upper80,
    }))
}

async fn week_target(
    state: Owner,
    Path(date): Path<LocalDate>,
    Query(params): Query<TodayParams>,
) -> Result<Json<TargetPayload>, StatusCode> {
    let day = date.day();
    let today = reporting_today(params.today);
    let target = state
        .db(move |conn, user_id| reporting::target_for_day_at(conn, user_id, day, &today))
        .await?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(target))
}

pub(crate) fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/goal", get(get_goal).post(set_goal))
        .route("/api/v1/goal-prior", get(preview_prior))
        .route("/api/v1/targets/{date}", get(week_target))
        .route("/api/v1/check-ins", get(check_ins::history))
        .route(
            "/api/v1/check-ins/{date}",
            get(check_ins::preview).post(check_ins::check_in),
        )
}
#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use chrono::{Duration, NaiveDate};
    use std::sync::Arc;
    use tower::ServiceExt;
    use tracker_core::food::FoodSource;
    use tracker_db::foods;

    fn goal_input(started_on: &str) -> super::NewGoal {
        super::NewGoal {
            rate_kg_week: Some(-0.5),
            rate_percent_week: None,
            protein_g_kg: 1.5,
            fat_g_kg: 0.8,
            started_on: started_on.into(),
            prior_mean: 2400.0,
            prior_sd: 400.0,
            target_weight_kg: None,
        }
    }

    #[test]
    fn confirmed_start_keeps_utc_boundary_when_phone_day_is_later() {
        let utc_day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        for (start, accepted) in [
            ("2025-12-31", true),
            ("2026-01-01", true),
            ("2026-01-02", false),
        ] {
            assert_eq!(
                super::confirmed_program_prior(&goal_input(start), || utc_day).is_ok(),
                accepted,
                "{start}",
            );
        }
        // Extra phone-day input remains ignored by this legacy HTTP body.
        let goal: super::NewGoal = serde_json::from_value(serde_json::json!({
            "rate_kg_week": -0.5, "protein_g_kg": 1.5, "fat_g_kg": 0.8,
            "started_on": "2026-01-02", "prior_mean": 2400.0, "prior_sd": 400.0,
            "today": "2026-01-02",
        }))
        .unwrap();
        assert!(matches!(
            super::confirmed_program_prior(&goal, || utc_day),
            Err(StatusCode::BAD_REQUEST)
        ));
    }

    #[test]
    fn invalid_confirmation_does_not_consult_the_clock() {
        let bad_prior = super::NewGoal {
            prior_sd: -1.0,
            ..goal_input("2026-01-01")
        };
        let bad_date = goal_input("not a date");
        let bad_target = super::NewGoal {
            target_weight_kg: Some(0.0),
            ..goal_input("2026-01-01")
        };
        for goal in [bad_prior, bad_date, bad_target] {
            assert!(matches!(
                super::confirmed_program_prior(&goal, || panic!("clock called too early")),
                Err(StatusCode::BAD_REQUEST)
            ));
        }
    }

    #[tokio::test]
    async fn goal_endpoint_and_missing_targets() {
        let (_dir, database, conn) = crate::fixtures::database(&["test-user"]);
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let payload = serde_json::json!({"rate_kg_week":-0.5, "protein_g_kg":1.5, "fat_g_kg":0.8,
            "started_on":"2026-01-01", "prior_mean":2400.0, "prior_sd":400.0});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/goal")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/goal")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["rate_kg_week"], -0.5);
        assert_eq!(saved["prior_mean"], 2400.0);
        let percent = serde_json::json!({"rate_percent_week":-0.5, "protein_g_kg":1.5, "fat_g_kg":0.8,
            "started_on":"2026-02-01", "prior_mean":2300.0, "prior_sd":350.0});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/goal")
                    .header("content-type", "application/json")
                    .body(Body::from(percent.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/goal")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["rate_percent_week"], -0.5);
        assert!(saved["rate_kg_week"].is_null());
        assert_eq!(saved["prior_mean"], 2300.0);
        assert_eq!(saved["started_on"], "2026-02-01");
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/targets/2026-01-06")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
    #[tokio::test]
    async fn historical_targets_keep_weekday_variation() {
        let (_dir, database, conn) = crate::fixtures::database(&["test-user"]);
        for (weekday, calories) in [(0, 2000.0), (1, 2200.0)] {
            tracker_db::historical_targets::save(
                &conn,
                "test-user",
                &tracker_db::historical_targets::HistoricalTarget {
                    program_date: "2026-01-05".into(),
                    weekday,
                    calories,
                    fat_g: 60.0,
                    protein_g: 120.0,
                    carbohydrate_g: 245.0,
                    expenditure_kcal: Some(2500.0),
                },
            )
            .unwrap();
        }
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        for (date, calories) in [("2026-01-05", 2000.0), ("2026-01-06", 2200.0)] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(format!("/api/v1/targets/{date}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let target: serde_json::Value =
                serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap())
                    .unwrap();
            assert_eq!(target["calories"], calories);
            assert_eq!(target["source"], "import");
            assert!(target["fibre_g"].is_null());
        }
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/targets/2026-01-13")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
    #[tokio::test]
    async fn monday_check_in_seeds_targets_from_profile() {
        let (_dir, database, mut conn) = crate::fixtures::database(&["test-user"]);
        tracker_db::profile::save(
            &conn,
            "test-user",
            &tracker_db::profile::Profile {
                formula_sex: "male".into(),
                birth_date: "1990-01-01".into(),
                height_cm: 180.0,
                activity_factor: 1.2,
            },
        )
        .unwrap();
        tracker_db::goals::start_program(
            &mut conn,
            &tracker_db::goals::ProgramInput::configuration(
                "test-user",
                Some(-0.5),
                None,
                1.5,
                0.8,
            ),
        )
        .unwrap();
        tracker_db::weigh_ins::add(
            &conn,
            &tracker_db::weigh_ins::NewWeighIn {
                user_id: "test-user",
                measured_at: "2026-01-04T12:00:00Z",
                local_date: "2026-01-04",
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
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/check-ins/2026-01-06")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/check-ins/2026-01-05")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let target: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(target["calories"], 1550.0);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/targets/2026-01-07")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(saved["week_start"], "2026-01-05");
        assert_eq!(saved["calories"], 1550.0);
    }
    #[tokio::test]
    async fn check_in_uses_logged_intake_after_fourteen_complete_days() {
        let (_dir, database, mut conn) = crate::fixtures::database(&["test-user"]);
        tracker_db::profile::save(
            &conn,
            "test-user",
            &tracker_db::profile::Profile {
                formula_sex: "male".into(),
                birth_date: "1990-01-01".into(),
                height_cm: 180.0,
                activity_factor: 1.2,
            },
        )
        .unwrap();
        tracker_db::goals::start_program(
            &mut conn,
            &tracker_db::goals::ProgramInput::configuration("test-user", Some(0.0), None, 1.5, 0.8),
        )
        .unwrap();
        let food_id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Custom,
                source_id: None,
                name: "Meal".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 2400.0)],
                portions: vec![foods::NewPortion {
                    name: "1 serving".into(),
                    grams: 100.0,
                    is_label_serving: true,
                }],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        let portion_id = foods::portions(&conn, &food_id).unwrap().remove(0).id;
        let monday = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        for offset in (1..=14).rev() {
            let day = (monday - Duration::days(offset)).to_string();
            let instant = format!("{day}T12:00:00Z");
            tracker_db::weigh_ins::add(
                &conn,
                &tracker_db::weigh_ins::NewWeighIn {
                    user_id: "test-user",
                    measured_at: &instant,
                    local_date: &day,
                    time_zone: "UTC",
                    kg: 80.0,
                },
            )
            .unwrap();
            tracker_db::diary::add_entry(
                &mut conn,
                &tracker_db::diary::NewEntry {
                    user_id: "test-user",
                    food_id: &food_id,
                    portion_id: &portion_id,
                    quantity: 1.0,
                    eaten_at: &instant,
                    local_date: &day,
                    time_zone: "UTC",
                },
            )
            .unwrap();
        }
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let response = router
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/check-ins/2026-01-05")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let target: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert!(target["calories"].as_f64().unwrap() > 2000.0);
        assert!(target["calories"].as_f64().unwrap() < 2400.0);
    }
}
