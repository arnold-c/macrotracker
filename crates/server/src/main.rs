//! Food and diary API; every SQLite operation runs off the async executor.

mod ai;
mod ai_debug;
mod ai_key;
mod ai_vault;
mod auth;
mod check_ins;
mod custom_foods;
mod describe;
mod diary;
mod diary_recipes;
#[cfg(test)]
mod diary_recipes_tests;
mod food_api;
mod food_classifier;
mod import;
mod label_scan;
mod library;
mod macro_reports;
mod maintenance;
mod off;
mod personal_data;
mod programs;
mod recipe_import;
mod recipes;
mod reporting;
mod request_context;
mod restore;
mod serving_lookup;
mod sharing;
mod user_settings;
mod weigh_ins;
use reporting::{
    ExpenditurePoint, ReportParams, TargetPayload, TrendPoint, expenditure_history_at,
    formula_prior_for,
};
use request_context::{CreatedEntry, LocalDate, Owner, reporting_today, utc_today};

use std::{
    net::SocketAddr,
    path::{Path as FilePath, PathBuf},
    process::Command,
    sync::Arc,
};

use axum::{
    Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    routing::get,
};
#[cfg(test)]
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use tracker_db::foods;

#[derive(Clone)]
struct AppState {
    database: Arc<PathBuf>,
}

impl From<Owner> for AppState {
    fn from(owner: Owner) -> Self {
        Self {
            database: owner.database,
        }
    }
}

#[derive(Deserialize)]
struct PriorParams {
    date: LocalDate,
    #[serde(default, rename = "today")]
    _today: Option<String>,
}

async fn expenditure_series(
    state: Owner,
    Query(params): Query<ReportParams>,
) -> Result<Json<Vec<ExpenditurePoint>>, StatusCode> {
    let day = params.date.day();
    let today = reporting_today(params.today);
    Ok(Json(
        state
            .db(move |conn, user_id| expenditure_history_at(conn, user_id, day, &today))
            .await?,
    ))
}

#[derive(Deserialize)]
struct OptionalDate {
    date: Option<LocalDate>,
    today: Option<LocalDate>,
}

#[derive(Deserialize)]
struct TodayParams {
    today: Option<LocalDate>,
}

async fn weight_trend(
    state: Owner,
    Query(params): Query<OptionalDate>,
) -> Result<Json<Vec<TrendPoint>>, StatusCode> {
    reporting::weight_trend(
        state,
        params.date.map(|date| date.day()),
        reporting_today(params.today),
    )
    .await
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

async fn set_goal(
    state: Owner,
    Json(goal): Json<NewGoal>,
) -> Result<(StatusCode, Json<CreatedEntry>), StatusCode> {
    let prior = tracker_core::expenditure::Prior::new(goal.prior_mean, goal.prior_sd)
        .ok_or(StatusCode::BAD_REQUEST)?;
    let start = LocalDate::try_from(goal.started_on.clone())
        .map_err(|_| StatusCode::BAD_REQUEST)?
        .day();
    if goal
        .target_weight_kg
        .is_some_and(|kg| !kg.is_finite() || kg <= 0.0)
        || start > utc_today()
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let id = state
        .db(move |conn, user_id| {
            tracker_db::goals::start_program_with_target(
                conn,
                user_id,
                goal.rate_kg_week,
                goal.rate_percent_week,
                goal.protein_g_kg,
                goal.fat_g_kg,
                &goal.started_on,
                prior,
                goal.target_weight_kg,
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

#[cfg(feature = "web")]
#[derive(rust_embed::RustEmbed)]
#[folder = "../../web/build/"]
struct WebAssets;

#[cfg(feature = "web")]
async fn frontend(uri: axum::http::Uri) -> axum::response::Response {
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

fn app(state: AppState) -> Router {
    let router = Router::new()
        .merge(diary::route())
        .merge(custom_foods::route())
        .merge(recipes::route())
        .merge(user_settings::route())
        .merge(weigh_ins::route())
        .merge(food_api::route())
        .merge(import::route())
        .merge(programs::route())
        .merge(label_scan::route())
        .merge(ai_debug::route())
        .merge(recipe_import::url_route())
        .merge(recipe_import::photo_route())
        .merge(restore::route())
        .merge(library::route())
        .merge(sharing::route())
        .route("/api/v1/describe", axum::routing::post(describe::describe))
        .route("/api/v1/ai/keys", get(ai_key::status).post(ai_key::add))
        .route(
            "/api/v1/ai/keys/{id}",
            axum::routing::delete(ai_key::remove),
        )
        .route("/api/v1/ai/selection", axum::routing::put(ai_key::select))
        .route(
            "/api/v1/ai/routing",
            axum::routing::put(ai_key::set_routing),
        )
        .route(
            "/api/v1/foods/classify",
            axum::routing::post(food_classifier::classify),
        )
        .route(
            "/api/v1/foods/serving-lookup",
            axum::routing::post(serving_lookup::lookup),
        )
        .route("/api/v1/weight-trend", get(weight_trend))
        .route("/api/v1/expenditure", get(expenditure_series))
        .route("/api/v1/goal", get(get_goal).post(set_goal))
        .route("/api/v1/goal-prior", get(preview_prior))
        .route("/api/v1/targets/{date}", get(week_target))
        .route(
            "/api/v1/check-ins/{date}",
            axum::routing::post(check_ins::check_in),
        );
    let router = router.with_state(state);
    #[cfg(feature = "web")]
    {
        router.fallback(frontend)
    }
    #[cfg(not(feature = "web"))]
    {
        router
    }
}

// Cargo aliases cannot wrap external commands. The run-web alias builds
// the binary normally, then this launcher re-executes it via Proton Pass CLI.
// No secret is injected into Cargo or its build scripts.
fn pass_cli_command(executable: &FilePath) -> Command {
    let mut command = Command::new("pass-cli");
    command
        .args(["run", "--env-file", ".env/server.env", "--"])
        .arg(executable);
    command
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if maintenance::run(std::env::args().skip(1).collect())? {
        return Ok(());
    }
    if std::env::args_os()
        .skip(1)
        .any(|arg| arg == std::ffi::OsStr::new("--with-pass-cli"))
    {
        let status = pass_cli_command(&std::env::current_exe()?).status()?;
        if !status.success() {
            std::process::exit(status.code().unwrap_or(1));
        }
        return Ok(());
    }
    let database = std::env::var_os("TRACKER_DATABASE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data/tracker.sqlite"));
    let address: SocketAddr = std::env::var("TRACKER_LISTEN")
        .unwrap_or_else(|_| "127.0.0.1:3000".into())
        .parse()?;
    let user_id = std::env::var("TRACKER_USER_ID").unwrap_or_else(|_| "single-user".into());
    drop(tracker_db::open(&database)?);
    let state = AppState {
        database: Arc::new(database),
    };
    let auth = auth::initialize(state.clone(), &user_id)?;
    ai_key::initialize()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    library::start(state.clone())
        .await
        .map_err(|code| format!("Could not resume library imports: {code}"))?;
    axum::serve(listener, auth::protect(app(state), auth)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;
    use tracker_core::food::FoodSource;

    #[tokio::test]
    async fn personal_read_responses_keep_exact_json_shapes() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute_batch(
            "INSERT INTO users(id) VALUES ('test');
             INSERT INTO profiles(user_id,formula_sex,birth_date,height_cm,activity_factor)
             VALUES ('test','female','1990-01-01',165,1.3);
             INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg)
             VALUES ('weight','test','2026-01-01T12:00:00Z','2026-01-01','UTC',80.2);
             INSERT INTO foods(id,source,name) VALUES ('food','cnf','Food');
             INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
             VALUES ('entry','test','food',1,100,'2026-01-01T12:00:00Z','2026-01-01','UTC');
             INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES ('entry','energy',100);",
        ).unwrap();
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test".into(),
        });
        for (path, expected) in [
            (
                "/api/v1/profile",
                r#"{"formula_sex":"female","birth_date":"1990-01-01","height_cm":165.0,"activity_factor":1.3}"#,
            ),
            (
                "/api/v1/weigh-ins",
                r#"[{"id":"weight","measured_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","kg":80.2}]"#,
            ),
            (
                "/api/v1/diary?date=2026-01-01",
                r#"[{"id":"entry","food_id":"food","food_name":"Food","is_recipe":false,"recipe_modified":false,"can_share":false,"brand":null,"portion_id":"100g","portion_name":"100 g","quantity":1.0,"grams":100.0,"eaten_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","time_zone":"UTC","nutrients":[{"key":"energy","amount":100.0}]}]"#,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert_eq!(body.as_ref(), expected.as_bytes(), "{path}");
        }
    }

    #[tokio::test]
    async fn researched_copy_preserves_nutrition_evidence_and_later_edits() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test')", [])
            .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database.clone()),
            user_id: "test".into(),
        });
        let reference = serde_json::json!({"quantity":2.0,"label":"tsp","grams":5.6,
            "url":"https://example.com/source","quote":"1 tsp weighs 2.8 g","note":"Metric level teaspoon estimate."});
        let mut payload = serde_json::json!({"name":"Garlic powder copy","brand":null,"barcodes":[],
            "nutrients":{"energy":331,"protein":16.6},"portions":[{"name":"2 tsp","grams":5.6,"is_label_serving":true}],
            "portion_reference":reference});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/custom-foods")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let created: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let id = created["id"].as_str().unwrap();
        payload.as_object_mut().unwrap().remove("portion_reference");
        payload["revise_history"] = serde_json::json!(false);
        payload["portions"][0]["grams"] = serde_json::json!(6.0);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/v1/custom-foods/{id}"))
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
                    .uri(format!("/api/v1/foods/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let food: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(food["portion_reference"], reference);
        assert_eq!(food["portions"][0]["grams"], 6.0);
        assert!(
            food["nutrients"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n["key"] == "energy" && n["amount_per_100g"] == 331.0)
        );
        let conn = tracker_db::open(&database).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM foods", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn run_web_launches_pass_cli_without_passing_a_secret_on_command_line() {
        let command = pass_cli_command(FilePath::new("/tmp/tracker-server"));
        assert_eq!(command.get_program(), "pass-cli");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(
            args,
            [
                "run",
                "--env-file",
                ".env/server.env",
                "--",
                "/tmp/tracker-server"
            ]
        );
    }

    #[cfg(feature = "web")]
    #[tokio::test]
    async fn serves_embedded_web_and_rejects_unknown_api_paths() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        tracker_db::open(&database).unwrap();
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        for path in ["/", "/foods", "/settings", "/settings/accounts"] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert!(
                response.headers()["content-type"]
                    .to_str()
                    .unwrap()
                    .starts_with("text/html")
            );
        }
        let wasm = <WebAssets as rust_embed::RustEmbed>::iter()
            .find(|name| name.ends_with(".wasm"))
            .expect("scanner WASM in web build");
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/{wasm}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "application/wasm");
        assert!(
            response.headers()["cache-control"]
                .to_str()
                .unwrap()
                .contains("immutable")
        );
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/missing")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn expenditure_requires_ten_paired_days_and_keeps_reference_separate() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test')", [])
            .unwrap();
        tracker_db::goals::start_program(
            &mut conn,
            "test",
            Some(0.0),
            None,
            1.5,
            0.8,
            "2026-01-01",
            tracker_core::expenditure::Prior::new(2000.0, 400.0).unwrap(),
        )
        .unwrap();
        tracker_db::reference_expenditure::save(&conn, "test", "2026-01-15", 9999.0).unwrap();
        let food_id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Custom,
                source_id: None,
                name: "Meal".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 2400.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        for offset in 0..15 {
            let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + Duration::days(offset);
            let text = day.to_string();
            let instant = format!("{text}T12:00:00Z");
            tracker_db::weigh_ins::add(
                &conn,
                &tracker_db::weigh_ins::NewWeighIn {
                    user_id: "test",
                    measured_at: &instant,
                    local_date: &text,
                    time_zone: "UTC",
                    kg: 80.0,
                },
            )
            .unwrap();
            if offset < 14 {
                tracker_db::diary::add_entry(
                    &mut conn,
                    &tracker_db::diary::NewEntry {
                        user_id: "test",
                        food_id: &food_id,
                        portion_id: foods::GRAMS_100_ID,
                        quantity: 1.0,
                        eaten_at: &instant,
                        local_date: &text,
                        time_zone: "UTC",
                    },
                )
                .unwrap();
            }
        }
        let end = NaiveDate::from_ymd_opt(2026, 1, 15).unwrap();
        let points = expenditure_history_at(&conn, "test", end, "2026-01-16").unwrap();
        assert!(
            points[..9]
                .iter()
                .all(|point| point.kcal == Some(2000.0) && !point.updated)
        );
        assert!(points[9].updated);
        assert!(points[13].kcal.unwrap() > 2000.0 && points[13].kcal.unwrap() < 2400.0);
        assert_eq!(points[14].intake_kcal, None);
        assert!(!points[14].updated);
        assert_eq!(points[14].kcal, points[13].kcal);
        assert!(points[14].upper80.unwrap() > points[13].upper80.unwrap());
        assert_eq!(points[14].reference_kcal, Some(9999.0));

        // An explicit complete marker cannot turn an empty day into zero
        // intake; an incomplete marker excludes even a non-empty day.
        tracker_db::summary::set_complete(&conn, "test", "2026-01-15", true).unwrap();
        let marked = expenditure_history_at(&conn, "test", end, "2026-01-16").unwrap();
        assert_eq!(marked[14].intake_kcal, None);
        assert_eq!(marked[13].intake_kcal, Some(2400.0));
        tracker_db::summary::set_complete(&conn, "test", "2026-01-14", false).unwrap();
        let incomplete = expenditure_history_at(&conn, "test", end, "2026-01-16").unwrap();
        assert_eq!(incomplete[13].intake_kcal, None);
        assert_eq!(incomplete[14].intake_kcal, None);
    }

    #[tokio::test]
    async fn weight_chart_summary_and_expenditure_share_latent_weight() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        tracker_db::goals::start_program(
            &mut conn,
            "test-user",
            Some(0.0),
            None,
            1.5,
            0.8,
            "2026-01-01",
            tracker_core::expenditure::Prior::new(2000.0, 400.0).unwrap(),
        )
        .unwrap();
        for (date, kg) in [("2026-01-01", 80.0), ("2026-01-03", 81.0)] {
            let instant = format!("{date}T12:00:00Z");
            tracker_db::weigh_ins::add(
                &conn,
                &tracker_db::weigh_ins::NewWeighIn {
                    user_id: "test-user",
                    measured_at: &instant,
                    local_date: date,
                    time_zone: "UTC",
                    kg,
                },
            )
            .unwrap();
        }
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        let fetch = |path: &'static str| {
            let router = router.clone();
            async move {
                let response = router
                    .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                    .await
                    .unwrap();
                serde_json::from_slice::<serde_json::Value>(
                    &to_bytes(response.into_body(), 20000).await.unwrap(),
                )
                .unwrap()
            }
        };
        let weights = fetch("/api/v1/weight-trend?date=2026-01-03&today=2026-01-04").await;
        let expenditure = fetch("/api/v1/expenditure?date=2026-01-03&today=2026-01-04").await;
        let summary = fetch("/api/v1/summary/today?date=2026-01-03&today=2026-01-04").await;
        assert_eq!(weights[2]["kg"], expenditure[2]["trend_kg"]);
        assert_eq!(summary["trend_kg"], weights[2]["kg"]);
        assert!(weights[1]["kg"].as_f64().unwrap() > 0.0);
        assert!(
            expenditure[2]["lower50"].as_f64().unwrap()
                > expenditure[2]["lower80"].as_f64().unwrap()
        );
    }

    #[tokio::test]
    async fn food_without_named_portions_can_be_logged_by_grams() {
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
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(detail["default_portion_id"], "1g");
        assert_eq!(detail["default_quantity"], 100.0);
        assert_eq!(detail["portions"][0]["name"], "1 g");
        assert_eq!(detail["portions"][1]["name"], "1 oz");
        assert_eq!(detail["portions"][2]["name"], "100 g");
        let entry = serde_json::json!({"food_id":id,"portion_id":"100g","quantity":1.25,
            "eaten_at":"2026-01-01T12:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
        let response = router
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
        assert_eq!(response.status(), StatusCode::CREATED);
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/api/v1/diary?date=2026-01-01")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let entries: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(entries[0]["grams"], 125.0);
        assert_eq!(entries[0]["food_name"], "Plain food");
        assert_eq!(entries[0]["portion_name"], "100 g");
        assert_eq!(entries[0]["quantity"], 1.25);
        assert_eq!(entries[0]["nutrients"][0]["amount"], 125.0);
        let direct = serde_json::json!({"food_id":id,"portion_id":"1g","quantity":37.0,
            "eaten_at":"2026-01-01T14:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
        let response = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(dir.path().join("tracker.sqlite")),
            user_id: "test-user".into(),
        })
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/diary")
                .header("content-type", "application/json")
                .body(Body::from(direct.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let conn = tracker_db::open_existing(&dir.path().join("tracker.sqlite")).unwrap();
        let entries = tracker_db::diary::entries_for_day(&conn, "test-user", "2026-01-01").unwrap();
        assert_eq!(entries[1].grams, 37.0);
        assert_eq!(entries[1].nutrients[0].amount, 37.0);
        drop(conn);
        let ounces = serde_json::json!({"food_id":id,"portion_id":"1oz","quantity":2.0,
            "eaten_at":"2026-01-01T16:00:00Z","local_date":"2026-01-01","time_zone":"UTC"});
        let response = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(dir.path().join("tracker.sqlite")),
            user_id: "test-user".into(),
        })
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/diary")
                .header("content-type", "application/json")
                .body(Body::from(ounces.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let conn = tracker_db::open_existing(&dir.path().join("tracker.sqlite")).unwrap();
        let entries = tracker_db::diary::entries_for_day(&conn, "test-user", "2026-01-01").unwrap();
        assert_eq!(entries[2].portion_id, "1oz");
        assert!((entries[2].grams - 56.699_046_25).abs() < 1e-9);
        assert!((entries[2].nutrients[0].amount - 56.699_046_25).abs() < 1e-9);
    }

    #[tokio::test]
    async fn food_lookup_and_diary_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
        let id = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Cnf,
                source_id: Some("banana".into()),
                name: "Banana, raw".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 89.0)],
                portions: vec![foods::NewPortion {
                    name: "1 medium".into(),
                    grams: 118.0,
                    is_label_serving: false,
                }],
                barcodes: vec!["00064100144521".into()],
            },
        )
        .unwrap()
        .unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "test-user".into(),
        });
        for (uri, expected) in [
            ("/api/v1/foods/search?q=banana", "Banana, raw"),
            ("/api/v1/foods/barcode/064100144521", "Banana, raw"),
            (&format!("/api/v1/foods/{id}"), "1 medium"),
        ] {
            let response = router
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), 1_000_000).await.unwrap();
            assert!(String::from_utf8_lossy(&body).contains(expected));
        }
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/foods/missing")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let conn = tracker_db::open(&dir.path().join("tracker.sqlite")).unwrap();
        let portion_id = foods::portions(&conn, &id).unwrap().remove(0).id;
        drop(conn);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(detail["default_portion_id"], portion_id);
        let payload = serde_json::json!({
            "food_id": id, "portion_id": portion_id, "quantity": 1.5,
            "eaten_at": "2026-01-01T04:30:00Z", "local_date": "2025-12-31",
            "time_zone": "America/Toronto"
        });
        let mut invalid = payload.clone();
        invalid["portion_id"] = "missing".into();
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/diary")
                    .header("content-type", "application/json")
                    .body(Body::from(invalid.to_string()))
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
                    .uri("/api/v1/diary")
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
                    .uri("/api/v1/diary?date=2025-12-31")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let listed: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(listed[0]["grams"], 177.0);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let detail: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(detail["default_portion_id"], portion_id);
        assert_eq!(detail["default_quantity"], 1.5);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}?time=23%3A30"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let detail: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(detail["default_quantity"], 1.5);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/foods/{id}?time=25%3A00"))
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
                    .uri(format!("/api/v1/foods/usage?ids={id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let usage: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(usage[&id]["portion_name"], "1 medium");
        assert_eq!(usage[&id]["quantity"], 1.5);
        let amount = serde_json::json!({"portion_id": portion_id, "quantity": 2.0});
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/v1/diary/{entry_id}"))
                    .header("content-type", "application/json")
                    .body(Body::from(amount.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/diary?date=2025-12-31")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let listed: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(listed[0]["grams"], 236.0);
        let response = router
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri(format!("/api/v1/diary/{entry_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn check_in_uses_logged_intake_after_fourteen_complete_days() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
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
        tracker_db::goals::set_goal(&mut conn, "test-user", 0.0, 1.5, 0.8).unwrap();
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

    #[tokio::test]
    async fn monday_check_in_seeds_targets_from_profile() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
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
        tracker_db::goals::set_goal(&mut conn, "test-user", -0.5, 1.5, 0.8).unwrap();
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
    async fn historical_targets_keep_weekday_variation() {
        let dir = tempfile::tempdir().unwrap();
        let database = dir.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('test-user')", [])
            .unwrap();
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
    async fn goal_endpoint_and_missing_targets() {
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
}
