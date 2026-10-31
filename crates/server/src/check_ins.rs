//! Check-in validation errors are actionable domain messages, not bare HTTP 400s.
use crate::Owner;
use crate::reporting::{
    TargetPayload, expenditure_history_at, program_week_start, target_for_day_at,
};
use axum::{
    Json,
    extract::{Path, Query},
    http::StatusCode,
};
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use tracker_db::goals::{CheckInDecision, Decision, WeeklyTarget};
use tracker_db::rusqlite::Connection;

#[derive(Debug, Serialize)]
pub(super) struct Problem {
    code: &'static str,
    message: String,
}

impl Problem {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

type Checked<T> = tracker_db::rusqlite::Result<Result<T, Problem>>;
type Calculation = Checked<WeeklyTarget>;

/// Calculate the week's suggestion and save the targets the decision keeps.
fn decide(
    conn: &Connection,
    user: &str,
    week: NaiveDate,
    calculated_on: Option<NaiveDate>,
    decision: Decision,
) -> Calculation {
    let suggestion = match suggest(conn, user, week, calculated_on)? {
        Ok(suggestion) => suggestion,
        Err(problem) => return Ok(Err(problem)),
    };
    let previous = previous_target(conn, user, week)?.map(weekly_target);
    if decision == Decision::Rejected && previous.is_none() {
        return Ok(Err(Problem::new(
            "no_previous_target",
            "There are no earlier targets to keep. Accept the suggestion to set this week's targets.",
        )));
    }
    let decided_on = calculated_on.unwrap_or(week).to_string();
    tracker_db::goals::decide(
        conn,
        user,
        &suggestion,
        previous.as_ref(),
        decision,
        &decided_on,
    )
    .map(Ok)
}

/// The targets in effect before the check-in week: those of its preceding day.
fn previous_target(
    conn: &Connection,
    user: &str,
    week: NaiveDate,
) -> tracker_db::rusqlite::Result<Option<TargetPayload>> {
    let day = week - Duration::days(1);
    target_for_day_at(conn, user, day, &day.to_string())
}

/// Imported targets have no fibre amount, so derive it from calories.
fn weekly_target(target: TargetPayload) -> WeeklyTarget {
    WeeklyTarget {
        week_start: target.week_start,
        calories: target.calories,
        protein_g: target.protein_g,
        fat_g: target.fat_g,
        carbohydrate_g: target.carbohydrate_g,
        fibre_g: target
            .fibre_g
            .unwrap_or_else(|| tracker_core::targets::fibre_target(target.calories)),
    }
}

/// Calculate the week's targets without saving them.
fn suggest(
    conn: &Connection,
    user: &str,
    week: NaiveDate,
    calculated_on: Option<NaiveDate>,
) -> Checked<tracker_db::goals::Suggestion> {
    let current_week = calculated_on.is_some();
    let as_of = calculated_on.unwrap_or(week);
    let date = as_of.to_string();
    if program_week_start(conn, user, week)? != week {
        return Ok(Err(Problem::new(
            "invalid_week_start",
            "Choose the first day of the week configured in Settings → User.",
        )));
    }
    if as_of < week || program_week_start(conn, user, as_of)? != week {
        return Ok(Err(Problem::new(
            "invalid_calculation_date",
            "The calculation date must be within the selected check-in week.",
        )));
    }
    let goal = tracker_db::programs::for_date(conn, user, &date)?.and_then(|program| program.goal);
    let Some(goal) = goal else {
        return Ok(Err(Problem::new(
            "no_program",
            format!(
                "No active program covers the calculation date {date}. Start a program before confirming weekly targets."
            ),
        )));
    };
    let starting_today = goal.started_on.as_deref() == Some(date.as_str());
    if starting_today && !current_week {
        return Ok(Err(Problem::new(
            "program_has_no_prior_history",
            format!(
                "A historical boundary check-in at {date} needs program history from before that date. Use current-week confirmation to calculate from the active program and its own starting prior."
            ),
        )));
    }
    let weights = tracker_db::weigh_ins::list(conn, user)?;
    let latest = weights
        .iter()
        .filter_map(|weight| {
            let day = NaiveDate::parse_from_str(&weight.local_date, "%Y-%m-%d").ok()?;
            (day < as_of).then_some((day, weight.kg))
        })
        .max_by_key(|(day, _)| *day);
    let Some((last_day, last_kg)) = latest else {
        return Ok(Err(Problem::new(
            "missing_prior_weigh_in",
            format!(
                "This check-in needs a weigh-in dated before the calculation date {date}. Today's and later weigh-ins are excluded; recent earlier weigh-ins, including those recorded this week, can be used."
            ),
        )));
    };
    if (as_of - last_day).num_days() > 28 {
        return Ok(Err(Problem::new(
            "stale_prior_weigh_in",
            format!(
                "The latest weigh-in before {date} is {last_day}, more than 28 days earlier. Weekly check-in needs a weigh-in within the preceding 28 days."
            ),
        )));
    }
    let preceding = as_of - Duration::days(1);
    // Evidence stops yesterday relative to the calculation date, not UTC today.
    let history = expenditure_history_at(conn, user, preceding, &date)?;
    let inferred = history
        .last()
        .filter(|point| {
            goal.started_on
                .as_deref()
                .is_none_or(|start| point.date.as_str() >= start)
        })
        .and_then(|point| point.kcal.map(|estimate| (estimate, point.trend_kg)));
    // On a mid-week program's first day, its confirmed prior is the starting
    // estimate. Never borrow expenditure from the preceding program.
    let starting_prior = if starting_today && current_week {
        goal.prior_mean
            .zip(goal.prior_sd)
            .and_then(|(mean, sd)| tracker_core::expenditure::Prior::new(mean, sd))
            .map(|prior| (prior.mean, None))
    } else {
        None
    };
    let Some((estimate, trend_kg)) = inferred.or(starting_prior) else {
        return Ok(Err(Problem::new(
            "expenditure_unavailable",
            format!(
                "Expenditure for this program could not be estimated through {preceding}. Save your user profile or confirm the program's starting expenditure prior, and ensure a recent weigh-in exists before the calculation date."
            ),
        )));
    };
    let suggestion = tracker_db::goals::suggest(
        conn,
        &tracker_db::goals::CheckInInput {
            as_of: &date,
            ..tracker_db::goals::CheckInInput::boundary(
                user,
                &week.to_string(),
                estimate,
                trend_kg.unwrap_or(last_kg),
            )
        },
    );
    match suggestion {
        Ok(suggestion) => Ok(Ok(suggestion)),
        Err(tracker_db::rusqlite::Error::InvalidParameterName(reason))
            if reason == "unachievable target" =>
        {
            Ok(Err(Problem::new(
                "unachievable_target",
                "The program's weight-change rate and macro goals cannot produce valid calorie targets at this expenditure. Review the weekly rate and protein/fat goals.",
            )))
        }
        Err(error) => Err(error),
    }
}

type Rejection = (StatusCode, Json<Problem>);

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Params {
    as_of: Option<String>,
    today: Option<String>,
    /// Saving defaults to accepting the suggestion; previews ignore it.
    decision: Option<Decision>,
}

fn parse_date(text: &str, message: &'static str) -> Result<NaiveDate, Rejection> {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(Problem::new("invalid_date", message)),
        )
    })
}

/// The check-in week and, for current-week flows, its calculation date.
fn request_dates(date: &str, params: &Params) -> Result<(NaiveDate, Option<NaiveDate>), Rejection> {
    let week = parse_date(date, "Choose a valid check-in date.")?;
    let today = params
        .today
        .as_deref()
        .map(|date| parse_date(date, "Choose a valid local date."))
        .transpose()?;
    let as_of = params
        .as_of
        .as_deref()
        .map(|date| parse_date(date, "Choose a valid calculation date."))
        .transpose()?;
    Ok((week, as_of.or(today)))
}

fn database_problem(status: StatusCode) -> Rejection {
    (
        status,
        Json(Problem::new(
            "check_in_failed",
            "Could not calculate weekly targets due to a database error. Try again or check the server logs.",
        )),
    )
}

fn bad_request(problem: Problem) -> Rejection {
    (StatusCode::BAD_REQUEST, Json(problem))
}

/// Accept or reject the week's suggestion, saving the targets it keeps.
pub(super) async fn check_in(
    state: Owner,
    Path(date): Path<String>,
    Query(params): Query<Params>,
) -> Result<Json<TargetPayload>, Rejection> {
    let (week, calculated_on) = request_dates(&date, &params)?;
    let decision = params.decision.unwrap_or(Decision::Accepted);
    let result = state
        .db(move |conn, user| {
            // Keep program selection, inference and the saved target consistent
            // even if another tab starts or edits a program during confirmation.
            let tx = conn
                .transaction_with_behavior(tracker_db::rusqlite::TransactionBehavior::Immediate)?;
            let result = decide(&tx, user, week, calculated_on, decision)?;
            if result.is_ok() {
                tx.commit()?;
            }
            Ok(result)
        })
        .await
        .map_err(database_problem)?;
    result
        .map(|target| Json(target.into()))
        .map_err(bad_request)
}

#[derive(Serialize)]
pub(super) struct Preview {
    suggested: TargetPayload,
    /// The targets in effect before the week, which rejecting keeps.
    previous: Option<TargetPayload>,
}

/// The week's suggestion and the targets it would replace; nothing is saved.
pub(super) async fn preview(
    state: Owner,
    Path(date): Path<String>,
    Query(params): Query<Params>,
) -> Result<Json<Preview>, Rejection> {
    let (week, calculated_on) = request_dates(&date, &params)?;
    let result = state
        .db(move |conn, user| {
            Ok(match suggest(conn, user, week, calculated_on)? {
                Ok(suggestion) => Ok(Preview {
                    suggested: TargetPayload {
                        source: "suggested",
                        ..suggestion.target.into()
                    },
                    previous: previous_target(conn, user, week)?,
                }),
                Err(problem) => Err(problem),
            })
        })
        .await
        .map_err(database_problem)?;
    result.map(Json).map_err(bad_request)
}

/// Every recorded check-in decision, newest week first.
pub(super) async fn history(state: Owner) -> Result<Json<Vec<CheckInDecision>>, StatusCode> {
    state
        .db(|conn, user| tracker_db::goals::decisions(conn, user))
        .await
        .map(Json)
}

#[cfg(test)]
mod tests {
    use super::{Calculation, Problem, decide};

    /// Calculate and accept the week's targets, as the endpoint does by default.
    fn calculate(
        conn: &Connection,
        user: &str,
        week: NaiveDate,
        calculated_on: Option<NaiveDate>,
    ) -> Calculation {
        decide(
            conn,
            user,
            week,
            calculated_on,
            tracker_db::goals::Decision::Accepted,
        )
    }
    use crate::reporting::target_for_day_at;
    use axum::http::StatusCode;
    use chrono::NaiveDate;
    use std::sync::Arc;
    use tracker_db::rusqlite::Connection;
    use tracker_db::rusqlite::params;

    fn fixture() -> Connection {
        let conn = tracker_db::test_support::memory(&["user"]);
        tracker_db::test_support::maintenance_program(
            &conn,
            "user",
            "goal",
            "2026-01-01",
            tracker_core::expenditure::Prior::new(2500.0, 300.0).unwrap(),
        );
        conn
    }
    fn weight(conn: &Connection, day: &str) {
        tracker_db::test_support::weigh_in(conn, "user", day, 80.0);
    }
    fn problem(conn: &Connection, day: &str) -> Problem {
        let day = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
        calculate(conn, "user", day, None).unwrap().unwrap_err()
    }

    #[test]
    fn explains_missing_and_stale_prior_weigh_ins_without_using_future_weights() {
        let conn = fixture();
        weight(&conn, "2026-01-05");
        let missing = problem(&conn, "2026-01-05");
        assert_eq!(missing.code, "missing_prior_weigh_in");
        assert!(
            missing
                .message
                .contains("before the calculation date 2026-01-05")
        );
        weight(&conn, "2025-12-01");
        assert_eq!(problem(&conn, "2026-01-05").code, "stale_prior_weigh_in");
    }
    #[test]
    fn explains_new_program_and_missing_expenditure() {
        let conn = fixture();
        conn.execute("UPDATE goals SET started_on='2026-01-05'", [])
            .unwrap();
        assert_eq!(
            problem(&conn, "2026-01-05").code,
            "program_has_no_prior_history"
        );
        conn.execute("UPDATE goals SET started_on='2026-01-06'", [])
            .unwrap();
        assert_eq!(problem(&conn, "2026-01-05").code, "no_program");
        conn.execute(
            "UPDATE goals SET started_on='2026-01-01',prior_mean=NULL,prior_sd=NULL",
            [],
        )
        .unwrap();
        weight(&conn, "2026-01-04");
        assert_eq!(problem(&conn, "2026-01-05").code, "expenditure_unavailable");
    }
    #[tokio::test]
    async fn endpoint_returns_actionable_json_for_both_frontend_flows() {
        use axum::{
            body::{Body, to_bytes},
            http::Request,
        };
        use tower::ServiceExt;
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        tracker_db::test_support::maintenance_program(
            &conn,
            "user",
            "goal",
            "2026-01-01",
            tracker_core::expenditure::Prior::new(2500.0, 300.0).unwrap(),
        );
        weight(&conn, "2026-01-08");
        drop(conn);
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database),
            user_id: "user".into(),
        });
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
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let problem: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10_000).await.unwrap()).unwrap();
        assert_eq!(problem["code"], "missing_prior_weigh_in");
        assert!(
            problem["message"]
                .as_str()
                .unwrap()
                .contains("before the calculation date 2026-01-05")
        );
        let response = router
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/check-ins/2026-01-05?as_of=2026-01-09")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let target: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10_000).await.unwrap()).unwrap();
        assert_eq!(target["week_start"], "2026-01-05");
        assert_eq!(target["calories"], 2500.0);
    }

    #[test]
    fn check_in_uses_calculation_boundary_even_when_utc_has_not_reached_it() {
        let conn = fixture();
        conn.execute("UPDATE goals SET started_on='2099-01-01'", [])
            .unwrap();
        conn.execute(
            "INSERT INTO foods(id,source,name) VALUES ('food','custom','Food')",
            [],
        )
        .unwrap();
        for day in 1..=11 {
            let date = format!("2099-01-{day:02}");
            weight(&conn, &date);
            conn.execute("INSERT INTO log_entries(id,user_id,food_id,quantity,grams,eaten_at,local_date,time_zone)
                VALUES (?1,'user','food',1,100,?2,?1,'UTC')",
                tracker_db::rusqlite::params![date,format!("{date}T12:00:00Z")]).unwrap();
            conn.execute(
                "INSERT INTO log_nutrients(entry_id,nutrient_key,amount) VALUES (?1,'energy',3000)",
                [&date],
            )
            .unwrap();
        }
        let as_of = NaiveDate::from_ymd_opt(2099, 1, 12).unwrap();
        let week = crate::reporting::program_week_start(&conn, "user", as_of).unwrap();
        let history = crate::reporting::expenditure_history_at(
            &conn,
            "user",
            as_of - chrono::Duration::days(1),
            "2099-01-12",
        )
        .unwrap();
        let expected = history.last().unwrap().kcal.unwrap();
        assert_ne!(expected, 2500.0);
        let target = calculate(&conn, "user", week, Some(as_of))
            .unwrap()
            .unwrap();
        let kg = history.last().unwrap().trend_kg.unwrap();
        let expected_target = tracker_core::targets::weekly_targets(
            expected,
            0.0,
            kg,
            tracker_core::targets::MacroStrategy {
                protein_g_per_kg: 1.5,
                fat_g_per_kg: 0.8,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(target.calories, expected_target.calories);
        // A historical calculation ignores later evidence, including its day.
        weight(&conn, "2099-01-12");
        assert_eq!(
            calculate(&conn, "user", week, Some(as_of))
                .unwrap()
                .unwrap(),
            target
        );
    }

    #[test]
    fn resumed_midweek_program_uses_recent_weights_and_preserves_old_targets() {
        let conn = fixture();
        conn.execute(
            "UPDATE goals SET started_on='2026-09-29',rate_kg_week=-0.5",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,ended_on,prior_mean,prior_sd)
            VALUES ('old','user',0,1.5,0.8,'2026-08-01','2026-09-28',3000,300)", []).unwrap();
        weight(&conn, "2026-08-24");
        weight(&conn, "2026-09-30");
        weight(&conn, "2026-10-01");
        let old = tracker_db::goals::check_in(
            &conn,
            &tracker_db::goals::CheckInInput::boundary("user", "2026-09-28", 3000.0, 80.0),
        )
        .unwrap();
        assert_eq!(problem(&conn, "2026-09-28").code, "stale_prior_weigh_in");
        let week = NaiveDate::from_ymd_opt(2026, 9, 28).unwrap();
        let as_of = NaiveDate::from_ymd_opt(2026, 10, 2).unwrap();
        let target = calculate(&conn, "user", week, Some(as_of))
            .unwrap()
            .unwrap();
        assert_eq!(target.calories, 1950.0);
        assert_eq!(target.protein_g, 120.0);
        assert_eq!(
            tracker_db::goals::for_program_week(&conn, "user", "old", "2026-09-28").unwrap(),
            Some(old)
        );
        assert_eq!(
            tracker_db::goals::for_program_week(&conn, "user", "goal", "2026-09-28").unwrap(),
            Some(target)
        );
        assert_eq!(
            target_for_day_at(&conn, "user", week, "2026-10-02")
                .unwrap()
                .unwrap()
                .calories,
            3000.0
        );
        assert_eq!(
            target_for_day_at(&conn, "user", as_of, "2026-10-02")
                .unwrap()
                .unwrap()
                .calories,
            1950.0
        );
        // Repeating updates this program only. Today's/future weights cannot
        // change a calculation whose evidence stops yesterday.
        tracker_db::weigh_ins::add(
            &conn,
            &tracker_db::weigh_ins::NewWeighIn {
                user_id: "user",
                measured_at: "2026-10-02T12:00:00Z",
                local_date: "2026-10-02",
                time_zone: "UTC",
                kg: 160.0,
            },
        )
        .unwrap();
        assert_eq!(
            calculate(&conn, "user", week, Some(as_of))
                .unwrap()
                .unwrap()
                .protein_g,
            120.0
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM targets", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
    }

    #[test]
    fn a_program_starting_today_uses_its_own_confirmed_prior() {
        let conn = fixture();
        conn.execute("UPDATE goals SET started_on='2026-01-07'", [])
            .unwrap();
        conn.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,ended_on,prior_mean,prior_sd)
            VALUES ('old','user',0,1.5,0.8,'2026-01-01','2026-01-06',5000,300)", []).unwrap();
        weight(&conn, "2026-01-06");
        let week = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 1, 7).unwrap();
        assert_eq!(
            calculate(&conn, "user", week, Some(day))
                .unwrap()
                .unwrap()
                .calories,
            2500.0
        );
        // A live first-day check-in also works on the week boundary itself;
        // omitting the calculation date still means a historical calculation.
        conn.execute("UPDATE goals SET ended_on='2026-01-04' WHERE id='old'", [])
            .unwrap();
        conn.execute(
            "UPDATE goals SET started_on='2026-01-05' WHERE id='goal'",
            [],
        )
        .unwrap();
        weight(&conn, "2026-01-04");
        assert_eq!(
            calculate(&conn, "user", week, Some(week))
                .unwrap()
                .unwrap()
                .calories,
            2500.0
        );
        assert_eq!(
            problem(&conn, "2026-01-05").code,
            "program_has_no_prior_history"
        );
        let wrong_week = NaiveDate::from_ymd_opt(2026, 1, 12).unwrap();
        assert_eq!(
            calculate(&conn, "user", week, Some(wrong_week))
                .unwrap()
                .unwrap_err()
                .code,
            "invalid_calculation_date"
        );
    }

    #[test]
    fn respects_sunday_boundaries_and_preserves_successful_calculation() {
        let conn = fixture();
        tracker_db::preferences::set_week_start(&conn, "user", "sunday").unwrap();
        weight(&conn, "2026-01-03");
        let target = calculate(
            &conn,
            "user",
            NaiveDate::from_ymd_opt(2026, 1, 4).unwrap(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(target.week_start, "2026-01-04");
        assert_eq!(target.calories, 2500.0);
        assert_eq!(problem(&conn, "2026-01-05").code, "invalid_week_start");
        conn.execute(
            "UPDATE goals SET rate_kg_week=-10 WHERE id=?1",
            params!["goal"],
        )
        .unwrap();
        assert_eq!(problem(&conn, "2026-01-04").code, "unachievable_target");
    }

    #[test]
    fn rejecting_needs_earlier_targets_to_keep() {
        let conn = fixture();
        conn.execute("UPDATE goals SET started_on='2026-01-05'", [])
            .unwrap();
        weight(&conn, "2026-01-04");
        let week = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        let rejected = super::decide(
            &conn,
            "user",
            week,
            Some(week),
            tracker_db::goals::Decision::Rejected,
        )
        .unwrap()
        .unwrap_err();
        assert_eq!(rejected.code, "no_previous_target");
        assert!(
            tracker_db::goals::decisions(&conn, "user")
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn previews_then_records_a_rejected_suggestion_in_history() {
        use axum::{
            body::{Body, to_bytes},
            http::Request,
        };
        use tower::ServiceExt;
        let directory = tempfile::tempdir().unwrap();
        let database = directory.path().join("tracker.sqlite");
        let conn = tracker_db::open(&database).unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        tracker_db::test_support::maintenance_program(
            &conn,
            "user",
            "goal",
            "2026-01-01",
            tracker_core::expenditure::Prior::new(2500.0, 300.0).unwrap(),
        );
        weight(&conn, "2026-01-04");
        let last_week = tracker_db::goals::WeeklyTarget {
            week_start: "2025-12-29".into(),
            calories: 2000.0,
            protein_g: 120.0,
            fat_g: 64.0,
            carbohydrate_g: 236.0,
            fibre_g: 28.0,
        };
        tracker_db::goals::save_target(&conn, "user", "goal", &last_week).unwrap();
        let router = crate::request_context::fixture_app(crate::Owner {
            database: Arc::new(database.clone()),
            user_id: "user".into(),
        });
        let call = |method: &str, uri: &str| {
            let request = Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap();
            let router = router.clone();
            async move {
                let response = router.oneshot(request).await.unwrap();
                let status = response.status();
                let body = to_bytes(response.into_body(), 10_000).await.unwrap();
                (
                    status,
                    serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                )
            }
        };
        let (status, preview) = call("GET", "/api/v1/check-ins/2026-01-05?as_of=2026-01-07").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(preview["suggested"]["calories"], 2500.0);
        assert_eq!(preview["suggested"]["source"], "suggested");
        assert_eq!(preview["previous"]["calories"], 2000.0);
        let saved = |conn: &Connection| {
            tracker_db::goals::for_program_week(conn, "user", "goal", "2026-01-05").unwrap()
        };
        let conn = tracker_db::open(&database).unwrap();
        assert_eq!(saved(&conn), None, "previewing saves nothing");
        let (status, kept) = call(
            "POST",
            "/api/v1/check-ins/2026-01-05?as_of=2026-01-07&decision=rejected",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(kept["week_start"], "2026-01-05");
        assert_eq!(kept["calories"], 2000.0);
        assert_eq!(saved(&conn).unwrap().calories, 2000.0);
        let (status, history) = call("GET", "/api/v1/check-ins").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            history,
            serde_json::json!([{
                "goal_id": "goal",
                "week_start": "2026-01-05",
                "decided_on": "2026-01-07",
                "decision": "rejected",
                "suggested": {"calories": 2500.0, "protein_g": 120.0, "fat_g": 64.0, "carbohydrate_g": 361.0},
                "previous": {"calories": 2000.0, "protein_g": 120.0, "fat_g": 64.0, "carbohydrate_g": 236.0},
            }])
        );
        let (status, accepted) =
            call("POST", "/api/v1/check-ins/2026-01-05?as_of=2026-01-07").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(accepted["calories"], 2500.0);
        let (_, history) = call("GET", "/api/v1/check-ins").await;
        assert_eq!(history[0]["decision"], "accepted");
    }
}
