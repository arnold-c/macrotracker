//! Program dashboards use the same causal history as the main progress reports.
use crate::AppState;
use crate::Owner;
use crate::reporting::{ExpenditurePoint, FallbackDate, TrendPoint, fill_causal_trend};
use crate::request_context::{LocalDate, no_content_or_not_found};
use axum::{
    Json, Router,
    extract::{Path, Query},
    http::StatusCode,
    routing::{get, put},
};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use tracker_db::{programs::Program, rusqlite::Connection};

#[derive(Deserialize)]
struct Params {
    date: LocalDate,
}
#[derive(Serialize)]
pub struct ProgramSummary {
    #[serde(flatten)]
    pub program: Program,
    pub report_end: String,
    pub duration_days: i64,
    pub starting_weight_kg: Option<f64>,
    pub ending_weight_kg: Option<f64>,
    pub weight_change_kg: Option<f64>,
    pub starting_expenditure: Option<f64>,
    pub ending_expenditure: Option<f64>,
    pub expenditure_change: Option<f64>,
    pub logged_days: usize,
}
#[derive(Serialize)]
struct Report {
    summary: ProgramSummary,
    expenditure: Vec<ExpenditurePoint>,
    trend: Vec<TrendPoint>,
    weigh_ins: Vec<TrendPoint>,
}
struct ProgramReports {
    programs: Vec<Program>,
    history: Vec<ExpenditurePoint>,
    weights: Vec<tracker_db::weigh_ins::WeighIn>,
    end: NaiveDate,
}

impl ProgramReports {
    fn load(conn: &Connection, user: &str, end: NaiveDate) -> tracker_db::rusqlite::Result<Self> {
        let prepared = crate::reporting::prepare_history_at(conn, user, end, &end.to_string())?;
        let mut history = prepared.points;
        let measured: Vec<_> = prepared
            .weights
            .iter()
            .filter_map(|weight| {
                let day = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d").ok()?;
                (day <= end).then_some(tracker_core::trend::WeighIn {
                    day: day.num_days_from_ce(),
                    kg: weight.kg,
                })
            })
            .collect();
        let _ = fill_causal_trend(&mut history, &measured, FallbackDate::ExactDay);
        Ok(Self {
            programs: prepared.programs,
            history,
            weights: prepared.weights,
            end,
        })
    }

    fn summaries(&self) -> tracker_db::rusqlite::Result<Vec<ProgramSummary>> {
        let mut summaries = Vec::new();
        for program in &self.programs {
            let start = NaiveDate::parse_from_str(&program.started_on, "%Y-%m-%d")
                .map_err(|_| crate::reporting::bad_estimate())?;
            let through = program
                .ended_on
                .as_deref()
                .map(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d"))
                .transpose()
                .map_err(|_| crate::reporting::bad_estimate())?
                .unwrap_or(self.end)
                .min(self.end);
            if through < start {
                continue;
            }
            let report_end = through.to_string();
            let points = self.history.iter().filter(|point| {
                point.date.as_str() >= program.started_on.as_str()
                    && point.date.as_str() <= report_end.as_str()
            });
            let starting_weight_kg = points.clone().find_map(|point| point.trend_kg);
            let ending_weight_kg = points.clone().rev().find_map(|point| point.trend_kg);
            let starting_expenditure = points.clone().find_map(|point| point.kcal);
            let ending_expenditure = points.clone().rev().find_map(|point| point.kcal);
            let logged_days = points.filter(|point| point.intake_kcal.is_some()).count();
            summaries.push(ProgramSummary {
                program: program.clone(),
                report_end,
                duration_days: (through - start).num_days() + 1,
                starting_weight_kg,
                ending_weight_kg,
                starting_expenditure,
                ending_expenditure,
                logged_days,
                weight_change_kg: starting_weight_kg
                    .zip(ending_weight_kg)
                    .map(|(start, end)| end - start),
                expenditure_change: starting_expenditure
                    .zip(ending_expenditure)
                    .map(|(start, end)| end - start),
            });
        }
        Ok(summaries)
    }

    fn materialize(&self, summary: ProgramSummary) -> Report {
        let within = |date: &str| {
            date >= summary.program.started_on.as_str() && date <= summary.report_end.as_str()
        };
        let expenditure: Vec<_> = self
            .history
            .iter()
            .filter(|point| within(&point.date))
            .cloned()
            .collect();
        let trend = expenditure
            .iter()
            .filter_map(|point| {
                point.trend_kg.map(|kg| TrendPoint {
                    date: point.date.clone(),
                    kg,
                })
            })
            .collect();
        let weigh_ins = self
            .weights
            .iter()
            .filter(|weight| within(&weight.local_date))
            .map(|weight| TrendPoint {
                date: weight.local_date.clone(),
                kg: weight.kg,
            })
            .collect();
        Report {
            summary,
            expenditure,
            trend,
            weigh_ins,
        }
    }
}

#[cfg(test)]
fn reports(
    conn: &Connection,
    user: &str,
    end: NaiveDate,
) -> tracker_db::rusqlite::Result<Vec<Report>> {
    let source = ProgramReports::load(conn, user, end)?;
    Ok(source
        .summaries()?
        .into_iter()
        .map(|summary| source.materialize(summary))
        .collect())
}
async fn list(
    state: Owner,
    Query(params): Query<Params>,
) -> Result<Json<Vec<ProgramSummary>>, StatusCode> {
    let end = params.date.day();
    Ok(Json(
        state
            .db(move |conn, user| ProgramReports::load(conn, user, end)?.summaries())
            .await?,
    ))
}
async fn detail(
    state: Owner,
    Path(id): Path<String>,
    Query(params): Query<Params>,
) -> Result<Json<Report>, StatusCode> {
    let end = params.date.day();
    Ok(Json(
        state
            .db(move |conn, user| {
                let source = ProgramReports::load(conn, user, end)?;
                Ok(source
                    .summaries()?
                    .into_iter()
                    .find(|summary| summary.program.id == id)
                    .map(|summary| source.materialize(summary)))
            })
            .await?
            .ok_or(StatusCode::NOT_FOUND)?,
    ))
}
async fn delete(state: Owner, Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    if id == "default" {
        return Err(StatusCode::BAD_REQUEST);
    }
    no_content_or_not_found(
        state
            .db(move |conn, user| tracker_db::programs::delete(conn, user, &id))
            .await?,
    )
}

#[derive(Deserialize)]
struct TargetWeight {
    target_weight_kg: f64,
}

async fn set_target_weight(
    state: Owner,
    Path(id): Path<String>,
    Json(target): Json<TargetWeight>,
) -> Result<StatusCode, StatusCode> {
    if id == "default" || !target.target_weight_kg.is_finite() || target.target_weight_kg <= 0.0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    no_content_or_not_found(
        state
            .db(move |conn, user| {
                tracker_db::programs::set_target_weight(conn, user, &id, target.target_weight_kg)
            })
            .await?,
    )
}

pub fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/programs", get(list))
        .route("/api/v1/programs/{id}", get(detail).delete(delete))
        .route(
            "/api/v1/programs/{id}/target-weight",
            put(set_target_weight),
        )
}

#[cfg(test)]
mod tests {
    use super::{ProgramReports, ProgramSummary, Report, reports};
    use crate::reporting::expenditure_history_at;
    use crate::reporting::{FallbackDate, TrendPoint, fill_causal_trend};
    use axum::http::StatusCode;
    use chrono::Datelike;
    use chrono::NaiveDate;
    use tracker_db::rusqlite::Connection;
    #[tokio::test]
    async fn target_weight_endpoint_edits_archived_programs_and_checks_ownership() {
        use axum::{body::Body, http::Request};
        use tower::ServiceExt;
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("programs.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('owner'),('other')", [])
            .unwrap();
        let prior = tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap();
        let id = tracker_db::goals::start_program(
            &mut conn,
            "owner",
            Some(-0.5),
            None,
            1.5,
            0.8,
            "2026-01-01",
            prior,
        )
        .unwrap();
        tracker_db::goals::start_program(
            &mut conn,
            "owner",
            Some(0.0),
            None,
            1.5,
            0.8,
            "2026-02-01",
            prior,
        )
        .unwrap();
        let owner = crate::request_context::fixture_app(crate::Owner {
            database: database.clone().into(),
            user_id: "owner".into(),
        });
        let other = crate::request_context::fixture_app(crate::Owner {
            database: database.into(),
            user_id: "other".into(),
        });
        let request = |id: &str, kg: f64| {
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/programs/{id}/target-weight"))
                .header("content-type", "application/json")
                .body(Body::from(format!("{{\"target_weight_kg\":{kg}}}")))
                .unwrap()
        };
        assert_eq!(
            other.oneshot(request(&id, 75.0)).await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            owner
                .clone()
                .oneshot(request("default", 75.0))
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            owner
                .clone()
                .oneshot(request("missing", 75.0))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        for kg in [0.0, -1.0] {
            assert_eq!(
                owner
                    .clone()
                    .oneshot(request(&id, kg))
                    .await
                    .unwrap()
                    .status(),
                StatusCode::BAD_REQUEST
            );
        }
        assert_eq!(
            owner
                .clone()
                .oneshot(request(&id, 75.0))
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
        let response = owner
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/programs/{id}?date=2026-02-02"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(saved["summary"]["goal"]["target_weight_kg"], 75.0);
        assert_eq!(saved["summary"]["ended_on"], "2026-01-31");
        assert!(tracker_db::programs::delete(&mut conn, "owner", &id).unwrap());
        assert_eq!(
            owner.oneshot(request(&id, 74.0)).await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn delete_endpoint_checks_ownership_and_retires_the_dashboard() {
        use axum::{body::Body, http::Request};
        use tower::ServiceExt;
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("programs.sqlite");
        let mut conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('owner'),('other')", [])
            .unwrap();
        let id = tracker_db::goals::start_program(
            &mut conn,
            "owner",
            Some(0.0),
            None,
            1.5,
            0.8,
            "2026-01-01",
            tracker_core::expenditure::Prior::new(2400.0, 480.0).unwrap(),
        )
        .unwrap();
        let owner = crate::request_context::fixture_app(crate::Owner {
            database: database.clone().into(),
            user_id: "owner".into(),
        });
        let other = crate::request_context::fixture_app(crate::Owner {
            database: database.into(),
            user_id: "other".into(),
        });
        let request = |path: String| {
            Request::builder()
                .method("DELETE")
                .uri(path)
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            other
                .oneshot(request(format!("/api/v1/programs/{id}")))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            owner
                .clone()
                .oneshot(request("/api/v1/programs/default".into()))
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        assert!(
            tracker_db::goals::current(&conn, "owner")
                .unwrap()
                .is_some()
        );
        assert_eq!(
            owner
                .clone()
                .oneshot(request(format!("/api/v1/programs/{id}")))
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            owner
                .clone()
                .oneshot(request(format!("/api/v1/programs/{id}")))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        let response = owner
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/programs/{id}?date=2026-01-02"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(
            tracker_db::goals::current(&conn, "owner")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn default_program_keeps_intake_before_any_weigh_in() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user');
            INSERT INTO foods(id,source,name) VALUES ('food','custom','Food');
            INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('food','energy',2000);").unwrap();
        tracker_db::diary::add_entry(
            &mut conn,
            &tracker_db::diary::NewEntry {
                user_id: "user",
                food_id: "food",
                portion_id: "100g",
                quantity: 1.0,
                eaten_at: "2026-01-01T12:00:00Z",
                local_date: "2026-01-01",
                time_zone: "UTC",
            },
        )
        .unwrap();
        let history = expenditure_history_at(
            &conn,
            "user",
            NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(),
            "2026-01-03",
        )
        .unwrap();
        assert_eq!(history[0].intake_kcal, Some(2000.0));
        assert_eq!(history[0].kcal, None);
        let dashboards =
            reports(&conn, "user", NaiveDate::from_ymd_opt(2026, 1, 2).unwrap()).unwrap();
        assert_eq!(dashboards[0].summary.program.started_on, "2026-01-01");
        assert_eq!(dashboards[0].summary.logged_days, 1);
    }

    #[test]
    fn new_program_keeps_prior_history_and_default_targets() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        tracker_db::profile::save(
            &conn,
            "user",
            &tracker_db::profile::Profile {
                formula_sex: "female".into(),
                birth_date: "1990-01-01".into(),
                height_cm: 170.0,
                activity_factor: 1.4,
            },
        )
        .unwrap();
        conn.execute(
            "INSERT INTO foods(id,source,name) VALUES ('food','custom','Food')",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO food_nutrients(food_id,nutrient_key,amount_per_100g) VALUES ('food','energy',2400)",[]).unwrap();
        for day in 1..=25 {
            let date = format!("2026-01-{day:02}");
            conn.execute("INSERT INTO weigh_ins(id,user_id,measured_at,local_date,time_zone,kg) VALUES (?1,'user',?2,?1,'UTC',80)",tracker_db::rusqlite::params![date,format!("{date}T12:00:00Z")]).unwrap();
            tracker_db::diary::add_entry(
                &mut conn,
                &tracker_db::diary::NewEntry {
                    user_id: "user",
                    food_id: "food",
                    portion_id: "100g",
                    quantity: 1.0,
                    eaten_at: &format!("{date}T13:00:00Z"),
                    local_date: &date,
                    time_zone: "UTC",
                },
            )
            .unwrap();
        }
        let end = NaiveDate::from_ymd_opt(2026, 1, 25).unwrap();
        let before = expenditure_history_at(&conn, "user", end, "2026-01-26").unwrap();
        assert!(before[13].updated);
        let target = crate::reporting::target_for_day_at(&conn, "user", end, "2026-01-26")
            .unwrap()
            .unwrap();
        assert_eq!(target.source, "inferred");
        assert!((target.calories - before.last().unwrap().kcal.unwrap()).abs() < 1e-8);
        let first = tracker_db::goals::start_program(
            &mut conn,
            "user",
            Some(-0.25),
            None,
            1.5,
            0.8,
            "2026-01-16",
            tracker_core::expenditure::Prior::new(3000.0, 600.0).unwrap(),
        )
        .unwrap();
        let after = expenditure_history_at(&conn, "user", end, "2026-01-26").unwrap();
        for (old, new) in before.iter().zip(&after).take(15) {
            assert_eq!(old.date, new.date);
            assert_eq!(old.kcal, new.kcal);
            assert_eq!(old.trend_kg, new.trend_kg);
            assert_eq!(old.lower80, new.lower80);
            assert_eq!(old.upper80, new.upper80);
            assert_eq!(old.updated, new.updated);
        }
        assert_eq!(after[15].kcal, Some(3000.0));
        assert!(!after[15].updated);
        let first_history: Vec<_> = after
            .iter()
            .filter(|p| p.date.as_str() >= "2026-01-16" && p.date.as_str() < "2026-01-21")
            .map(|p| p.kcal)
            .collect();
        tracker_db::goals::start_program(
            &mut conn,
            "user",
            Some(0.0),
            None,
            1.5,
            0.8,
            "2026-01-21",
            tracker_core::expenditure::Prior::new(2200.0, 440.0).unwrap(),
        )
        .unwrap();
        let final_history = expenditure_history_at(&conn, "user", end, "2026-01-26").unwrap();
        assert_eq!(
            first_history,
            final_history
                .iter()
                .filter(|p| p.date.as_str() >= "2026-01-16" && p.date.as_str() < "2026-01-21")
                .map(|p| p.kcal)
                .collect::<Vec<_>>()
        );
        let dashboards = reports(&conn, "user", end).unwrap();
        assert_eq!(
            serde_json::to_value(&dashboards).unwrap(),
            serde_json::to_value(legacy_reports(&conn, "user", end).unwrap()).unwrap()
        );
        let source = ProgramReports::load(&conn, "user", end).unwrap();
        let summaries = source.summaries().unwrap();
        assert_eq!(
            serde_json::to_value(summaries).unwrap(),
            serde_json::to_value(
                dashboards
                    .iter()
                    .map(|report| &report.summary)
                    .collect::<Vec<_>>()
            )
            .unwrap()
        );
        assert_eq!(dashboards.len(), 3);
        let old = dashboards
            .iter()
            .find(|r| r.summary.program.id == first)
            .unwrap();
        assert_eq!(old.summary.duration_days, 5);
        assert_eq!(old.summary.report_end, "2026-01-20");
        assert_eq!(old.summary.starting_expenditure, Some(3000.0));
        assert_eq!(old.expenditure.len(), 5);
        assert!(
            old.trend
                .iter()
                .all(|p| p.date.as_str() >= "2026-01-16" && p.date.as_str() <= "2026-01-20")
        );
        assert!(reports(&conn, "other", end).unwrap().is_empty());
        let saved = tracker_db::goals::check_in(&conn, "user", "2026-01-19", 3000.0, 80.0).unwrap();
        let closed_target = crate::reporting::target_for_day_at(
            &conn,
            "user",
            NaiveDate::from_ymd_opt(2026, 1, 20).unwrap(),
            "2026-01-26",
        )
        .unwrap()
        .unwrap();
        assert_eq!(closed_target.source, "weekly");
        assert_eq!(closed_target.calories, saved.calories);
        let new_target = crate::reporting::target_for_day_at(
            &conn,
            "user",
            NaiveDate::from_ymd_opt(2026, 1, 21).unwrap(),
            "2026-01-26",
        )
        .unwrap()
        .unwrap();
        assert_eq!(new_target.source, "inferred");
        assert_eq!(new_target.calories, 2200.0);
        let past = crate::reporting::target_for_day_at(
            &conn,
            "user",
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            "2026-01-26",
        )
        .unwrap()
        .unwrap();
        assert!((past.calories - before[14].kcal.unwrap()).abs() < 1e-8);
        // Undoing a mistaken boundary restores the predecessor's inference,
        // without changing the later program or retaining deleted check-ins.
        assert!(tracker_db::programs::delete(&mut conn, "user", &first).unwrap());
        let repaired = expenditure_history_at(&conn, "user", end, "2026-01-26").unwrap();
        for (expected, actual) in before.iter().zip(&repaired).take(20) {
            assert_eq!(expected.kcal, actual.kcal);
            assert_eq!(expected.trend_kg, actual.trend_kg);
        }
        assert_eq!(repaired[20].kcal, Some(2200.0));
        let repaired_target = crate::reporting::target_for_day_at(
            &conn,
            "user",
            NaiveDate::from_ymd_opt(2026, 1, 20).unwrap(),
            "2026-01-26",
        )
        .unwrap()
        .unwrap();
        assert_eq!(repaired_target.source, "inferred");
        assert_eq!(repaired_target.calories, before[19].kcal.unwrap());
        let last = tracker_db::goals::current(&conn, "user")
            .unwrap()
            .unwrap()
            .id;
        assert!(tracker_db::programs::delete(&mut conn, "user", &last).unwrap());
        let restored = expenditure_history_at(&conn, "user", end, "2026-01-26").unwrap();
        assert_eq!(
            before.iter().map(|p| p.kcal).collect::<Vec<_>>(),
            restored.iter().map(|p| p.kcal).collect::<Vec<_>>()
        );
    }
    // Temporary full materialization reference for the equivalence gate.
    fn legacy_reports(
        conn: &Connection,
        user: &str,
        end: NaiveDate,
    ) -> tracker_db::rusqlite::Result<Vec<Report>> {
        let programs = tracker_db::programs::timeline(conn, user, &end.to_string())?;
        let mut history = expenditure_history_at(conn, user, end, &end.to_string())?;
        let weights = tracker_db::weigh_ins::list(conn, user)?;
        let measured: Vec<_> = weights
            .iter()
            .filter_map(|w| {
                let date = NaiveDate::parse_from_str(&w.local_date, "%Y-%m-%d").ok()?;
                (date <= end).then_some(tracker_core::trend::WeighIn {
                    day: date.num_days_from_ce(),
                    kg: w.kg,
                })
            })
            .collect();
        let _ = fill_causal_trend(&mut history, &measured, FallbackDate::ExactDay);
        let mut result = Vec::new();
        for program in programs {
            let start = NaiveDate::parse_from_str(&program.started_on, "%Y-%m-%d")
                .map_err(|_| crate::reporting::bad_estimate())?;
            let through = program
                .ended_on
                .as_deref()
                .map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d"))
                .transpose()
                .map_err(|_| crate::reporting::bad_estimate())?
                .unwrap_or(end)
                .min(end);
            if through < start {
                continue;
            }
            let report_end = through.to_string();
            let within =
                |date: &str| date >= program.started_on.as_str() && date <= report_end.as_str();
            let expenditure: Vec<_> = history
                .iter()
                .filter(|p| within(&p.date))
                .cloned()
                .collect();
            let trend: Vec<_> = expenditure
                .iter()
                .filter_map(|p| {
                    p.trend_kg.map(|kg| TrendPoint {
                        date: p.date.clone(),
                        kg,
                    })
                })
                .collect();
            let weigh_ins = weights
                .iter()
                .filter(|w| within(&w.local_date))
                .map(|w| TrendPoint {
                    date: w.local_date.clone(),
                    kg: w.kg,
                })
                .collect();
            let starting_weight_kg = trend.first().map(|p| p.kg);
            let ending_weight_kg = trend.last().map(|p| p.kg);
            let starting_expenditure = expenditure.iter().find_map(|p| p.kcal);
            let ending_expenditure = expenditure.iter().rev().find_map(|p| p.kcal);
            let logged_days = expenditure
                .iter()
                .filter(|p| p.intake_kcal.is_some())
                .count();
            result.push(Report {
                summary: ProgramSummary {
                    program,
                    report_end,
                    duration_days: (through - start).num_days() + 1,
                    starting_weight_kg,
                    ending_weight_kg,
                    weight_change_kg: starting_weight_kg
                        .zip(ending_weight_kg)
                        .map(|(start, end)| end - start),
                    starting_expenditure,
                    ending_expenditure,
                    expenditure_change: starting_expenditure
                        .zip(ending_expenditure)
                        .map(|(start, end)| end - start),
                    logged_days,
                },
                expenditure,
                trend,
                weigh_ins,
            });
        }
        Ok(result)
    }
}
